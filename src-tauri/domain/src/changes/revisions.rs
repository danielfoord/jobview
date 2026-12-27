//! Adding a revision of the design files, which Claude does, and saying what is thought of it, which only the user does.

use super::designing::Making;
use super::meant::{any_part, filled};
use super::{Res, World};
use crate::check::{Check, CheckView, Outcome, Test, Tester, needed};
use crate::designing::{Design, DesignView};
use crate::revision::{Kept, Revision, Verdict, lacking};
use crate::{Project, State};
use std::path::Path;

pub(crate) fn add(d: &mut Design, what: &str, files: &[String], making: &Making, world: &impl World) -> Res<String> {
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
    let lacks = lacking(making.kinds, &kept.iter().map(|k| k.file.as_str()).collect::<Vec<_>>());
    if !lacks.is_empty() {
        return Err(format!("The revision lacks {}. Make that first, and give all of its files.", lacks.join(", ")));
    }
    if let Some(last) = d.revisions.last().filter(|r| r.files == kept) {
        return Err(format!("The files are as they were in revision {}, so that is no new one.", last.number));
    }
    let number = d.revisions.last().map_or(1, |r| r.number + 1);
    let mut new = Revision { number, made_on: world.today(), what, files: kept, ..Default::default() };
    test(&mut new, making, world);
    let says = format!("Revision {number} added. {}", stands(&new, making));
    d.revisions.push(new);
    Ok(says)
}

/// Runs what JobView can test itself. What Claude said of those no longer counts, unless it is why one that fails is assumed.
fn test(r: &mut Revision, making: &Making, world: &impl World) {
    let files: Vec<_> = r.files.iter().map(|f| f.file.clone()).collect();
    for (test, found) in world.run(&needed(making.kinds, r.has_step()), &files, making.printer) {
        let assumed = r.checks.iter().position(|c| c.test == test && c.outcome == Outcome::Assumed);
        match (found, assumed) {
            (Err(wrong), Some(at)) => r.checks[at].despite = wrong,
            (found, _) => put(r, Check::tested(test, found)),
        }
    }
}

fn put(r: &mut Revision, check: Check) {
    r.checks.retain(|c| c.test != check.test);
    r.checks.push(check);
    r.checks.sort_by_key(|c| Test::ALL.iter().position(|t| *t == c.test));
}

/// What a revision waits for now.
fn stands(r: &Revision, making: &Making) -> String {
    let missing: Vec<_> = CheckView::all(&needed(making.kinds, r.has_step()), &r.checks).iter().filter_map(CheckView::missing).collect();
    match (missing.is_empty(), r.verdict) {
        (true, Some(Verdict::Approved)) => "It is approved".into(),
        (true, _) => "It waits for the user, who approves it in JobView's window".into(),
        (false, _) => format!("The user can't approve it yet. {}", missing.join(". ")),
    }
}

/// The newest revision, if its files are still what they were and it wasn't sent back.
pub(super) fn testable<'a>(d: &'a mut Design, world: &impl World) -> Res<&'a mut Revision> {
    let last = d.revisions.last_mut().ok_or("There is no revision to test yet.")?;
    if last.verdict == Some(Verdict::SentBack) {
        return Err(format!("Revision {} was sent back. Test the next one.", last.number));
    }
    if let Some(f) = last.files.iter().find(|f| world.digest_of(&f.file).ok().as_ref() != Some(&f.digest)) {
        return Err(format!("Since revision {} was added, {} changed. That has to be a new revision.", last.number, f.file));
    }
    Ok(last)
}

pub(crate) fn run_checks(d: &mut Design, making: &Making, world: &impl World) -> Res<String> {
    let last = testable(d, world)?;
    test(last, making, world);
    Ok(format!("Revision {} tested. {}", last.number, stands(last, making)))
}

/// What Claude says of a test. What JobView can test itself it does, and then that counts.
pub(crate) fn report(d: &mut Design, asked: Test, outcome: Outcome, says: &str, making: &Making, world: &impl World) -> Res<String> {
    let last = testable(d, world)?;
    if !needed(making.kinds, last.has_step()).contains(&asked) {
        return Err(format!("“{asked}” isn't tested on a part that is made like this one."));
    }
    let says = filled(says, if outcome == Outcome::Assumed { "Why it is assumed" } else { "How it was tested, and what came of it" })?;
    let files: Vec<_> = last.files.iter().map(|f| f.file.clone()).collect();
    let own = world.run(&[asked], &files, making.printer).into_iter().find(|(t, _)| *t == asked);
    let despite = match own {
        None => String::new(),
        Some((_, Err(wrong))) if outcome == Outcome::Assumed => wrong,
        Some((_, found)) => {
            let found = found.map_or_else(|wrong| format!("It failed: {wrong}"), |right| format!("It passed: {right}"));
            return Err(format!("JobView tests that itself, with run_checks. {found}"));
        }
    };
    let new = Check { test: asked, outcome, by: Tester::Claude, says, despite };
    if last.checks.contains(&new) {
        return Err("That is said already.".into());
    }
    // The user approved it as it was.
    let again = last.verdict.take().is_some();
    if again {
        (last.reviewed_on, last.comment) = (None, String::new());
    }
    let word = match outcome {
        Outcome::Passed => "passed, says Claude",
        Outcome::Failed => "failed, says Claude",
        Outcome::Assumed => "assumed",
    };
    put(last, new);
    Ok(format!("{asked}: {word}. {}{}", if again { "The user's approval was for before that. " } else { "" }, stands(last, making)))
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
    let untested: Vec<_> = d.checks.iter().filter_map(CheckView::missing).collect();
    if !untested.is_empty() {
        return Err(format!("Revision {revision} can't be approved yet. {}.", untested.join(". ")));
    }
    Ok(())
}
