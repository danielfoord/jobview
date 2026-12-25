//! Adding a revision of the design files, which Claude does, and saying what is thought of it, which only the user does.

use super::meant::{any_part, filled};
use super::{Res, World};
use crate::designing::{Design, DesignView};
use crate::order::Kind;
use crate::revision::{Kept, Revision, Verdict, lacking};
use crate::{Project, State};
use std::path::Path;

/// `kinds`: of the orders that make the part.
pub(crate) fn add(d: &mut Design, what: &str, files: &[String], kinds: &[Kind], world: &impl World) -> Res<String> {
    let what = filled(what, "What changed, and why")?;
    if let Some((phase, missing)) = d.unsettled() {
        return Err(format!("It is too early for a revision: the design is in the phase {phase}. {}.", missing.join(". ")));
    }
    let mut kept: Vec<Kept> = Vec::new();
    for asked in files {
        let file = world.in_design(Path::new(asked)).ok_or_else(|| format!("The design has no file {asked}. Give its path from the design's folder."))?;
        if !kept.iter().any(|k| k.file == file) {
            kept.push(Kept { digest: world.digest_of(&file)?, file });
        }
    }
    kept.sort_by(|a, b| a.file.cmp(&b.file));
    let lacks = lacking(kinds, &kept.iter().map(|k| k.file.as_str()).collect::<Vec<_>>());
    if !lacks.is_empty() {
        return Err(format!("The revision lacks {}. Make that first, and give all of its files.", lacks.join(", ")));
    }
    if let Some(last) = d.revisions.last().filter(|r| r.files == kept) {
        return Err(format!("The files are as they were in revision {}, so that is no new one.", last.number));
    }
    let number = d.revisions.last().map_or(1, |r| r.number + 1);
    d.revisions.push(Revision { number, made_on: world.today(), what, files: kept, ..Default::default() });
    Ok(format!("Revision {number} added. It waits for the user, who approves it in JobView's window"))
}

/// What the user says of the newest revision, in the window. Nothing else may make this change.
pub(crate) fn review(p: &mut Project, now: &State, part: &str, revision: u32, approved: bool, comment: &str, today: &str) -> Res<String> {
    let part = &any_part(now, part)?.part;
    let stands = now.designs.iter().find(|d| d.design.part == part.key).ok_or_else(|| format!("{} has no design.", part.name))?;
    if approved {
        may_be_approved(stands, revision)?;
    }
    let d = p.designs.iter_mut().find(|d| d.part == part.key).ok_or_else(|| format!("{} has no design.", part.name))?;
    let last = d.revisions.last_mut().filter(|r| r.number == revision).ok_or_else(|| not_the_newest(revision))?;
    let verdict = if approved { Verdict::Approved } else { Verdict::SentBack };
    if last.verdict == Some(verdict) {
        return Err(format!("Revision {revision} is {} already.", if approved { "approved" } else { "sent back" }));
    }
    let comment = if approved { comment.trim().into() } else { filled(comment, "What has to be different")? };
    (last.verdict, last.reviewed_on, last.comment) = (Some(verdict), Some(today.into()), comment);
    Ok(format!("{}: revision {revision} {}", part.name, if approved { "approved" } else { "sent back" }))
}

fn not_the_newest(revision: u32) -> String {
    format!("Revision {revision} isn't the newest one. Look at that first.")
}

fn may_be_approved(d: &DesignView, revision: u32) -> Res<()> {
    if d.design.revisions.last().is_none_or(|r| r.number != revision) {
        return Err(not_the_newest(revision));
    }
    if let Some((phase, missing)) = d.design.unsettled() {
        return Err(format!("It can't be approved yet: the design is back in the phase {phase}. {}.", missing.join(". ")));
    }
    if !d.changed.is_empty() {
        return Err(format!("Since revision {revision} was added, {} changed. That has to be a new revision.", d.changed.join(", ")));
    }
    if !d.lacks.is_empty() {
        return Err(format!("Revision {revision} lacks {}.", d.lacks.join(", ")));
    }
    Ok(())
}
