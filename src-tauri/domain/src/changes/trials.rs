//! What came of the first piece that was made from an approved revision. If it was right the revision's files become the
//! part's, and if not the works order that made it is to be done again.

use super::designing::Making;
use super::meant::{filled, order_mut, part_mut};
use super::revisions::testable;
use super::{Res, World, work};
use crate::check::{CheckView, needed};
use crate::design::{DesignFile, is_kicad, is_model, is_step};
use crate::designing::Design;
use crate::order::{Kind, of_trial};
use crate::revision::{Revision, Trial, Tried, Verdict};
use crate::{Project, State};
use serde::Deserialize;
use std::path::Path;

/// Something that was assumed or not known, and is now measured.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measured {
    /// Of a requirement or a finding.
    pub key: String,
    /// Such as `15.1 mm`.
    pub found: String,
}

pub(crate) fn record(d: &mut Design, outcome: Tried, says: &str, measured: Vec<Measured>, making: &Making, world: &impl World) -> Res<String> {
    if let Some((phase, missing)) = d.unsettled() {
        return Err(format!("There is nothing to try yet: the design is in the phase {phase}. {}.", missing.join(". ")));
    }
    let last = testable(d, world)?;
    let number = last.number;
    let untested: Vec<_> = CheckView::all(&needed(making.kinds, last.has_step()), &last.checks).iter().filter_map(CheckView::missing).collect();
    if last.verdict != Some(Verdict::Approved) || !untested.is_empty() {
        return Err(format!("The user hasn't approved revision {number} yet. A trial piece is made only after that."));
    }
    if outcome == Tried::Skipped && !measured.is_empty() {
        return Err("Without a trial piece nothing was measured on it.".into());
    }
    let says = filled(says, if outcome == Tried::Skipped { "Why none is needed" } else { "What was measured and seen" })?;
    let new = Trial { outcome, on: world.today(), says };
    if last.trial.as_ref().is_some_and(|t| (t.outcome, &t.says) == (new.outcome, &new.says)) {
        return Err("That is said already.".into());
    }
    last.trial = Some(new);
    for m in measured {
        settle(d, number, &m)?;
    }
    let left: Vec<_> = d.assumed().map(|r| format!("{} {}", r.key, r.text)).collect();
    match outcome {
        Tried::Failed => Ok(format!("The trial piece of revision {number} failed. The design needs a new revision")),
        // It would be released on what nobody looked at.
        Tried::Passed if !left.is_empty() => Err(format!("Measure on the trial piece whether this is so too, or ask the user to accept it: {}.", left.join("; "))),
        Tried::Passed => Ok(format!("The trial piece of revision {number} is right")),
        Tried::Skipped if left.is_empty() => Ok(format!("Revision {number} needs no trial piece")),
        Tried::Skipped => Ok(format!("Revision {number} needs no trial piece. Still assumed: {}", left.join("; "))),
    }
}

/// Gives an assumption its source, or a finding its answer.
fn settle(d: &mut Design, revision: u32, m: &Measured) -> Res<()> {
    let (key, found) = (m.key.trim(), filled(&m.found, "What was measured")?);
    let source = format!("the trial piece of revision {revision}");
    if let Some(r) = d.requirements.iter_mut().find(|r| r.key.eq_ignore_ascii_case(key)) {
        if !r.source.is_empty() {
            return Err(format!("{} is no assumption: it is from {}. Write what was measured in `says`.", r.key, r.source));
        }
        r.source = format!("{source}: {found}");
    } else if let Some(f) = d.findings.iter_mut().find(|f| f.key.eq_ignore_ascii_case(key)) {
        if !f.not_known {
            return Err(format!("{} is answered already: {}. Write what was measured in `says`.", f.key, f.answer));
        }
        (f.answer, f.source, f.not_known) = (found, source, false);
    } else {
        return Err(format!("There is no requirement or finding {key} in this design."));
    }
    Ok(())
}

/// What a trial means for the part and its works orders. `was`: the design before the change. Says what it did.
pub(crate) fn follow(p: &mut Project, now: &State, was: &Design, is: &Design, kinds: &[Kind], world: &impl World) -> Res<Vec<String>> {
    let before = |r: &Revision| was.revisions.iter().find(|x| x.number == r.number).and_then(|x| x.trial.as_ref());
    let Some((at, trial)) = is.revisions.iter().enumerate().rev().find_map(|(at, r)| Some((at, r.trial.as_ref().filter(|t| Some(*t) != before(r))?))) else {
        return Ok(vec![]);
    };
    if !trial.outcome.releases() {
        return again(p, now, was);
    }
    if at + 1 < is.revisions.len() { Ok(vec![]) } else { release(p, is, kinds, world) }
}

/// The order that made a piece that isn't right is to be done again.
fn again(p: &mut Project, now: &State, d: &Design) -> Res<Vec<String>> {
    let Some(o) = of_trial(now.makers(&d.part), d.approved_on()).filter(|o| o.has_begun()) else { return Ok(vec![]) };
    let used = now.orders.iter().find(|x| x.has_begun() && x.order.parts.contains_key(&d.part));
    if let Some(user) = used {
        return Ok(vec![format!("{} stays as it is, because {} has used what it made. Put both back to not started if the part has to be made again.", o.title(), user.title())]);
    }
    if let Err(why) = work::reopen(p, now, &o.order.key) {
        return Ok(vec![format!("{} stays as it is. {why}", o.title())]);
    }
    order_mut(p, &o.order.key)?.steps.iter_mut().for_each(|s| s.done = false);
    Ok(vec![format!("{} is back to not started, with none of its steps ticked", o.title())])
}

/// What to show of a revision: its STEP files, its print files and its boards, or else whatever can be shown.
fn shown(r: &Revision) -> Vec<&str> {
    let ends = |f: &str, with: &str| f.to_lowercase().ends_with(with);
    let files = || r.files.iter().map(|f| f.file.as_str());
    let mut all: Vec<_> = files().filter(|f| is_step(Path::new(f)) || ends(f, ".3mf") || ends(f, ".kicad_pcb")).collect();
    if all.is_empty() {
        all = files().filter(|f| is_model(Path::new(f)) || is_kicad(Path::new(f))).collect();
    }
    all.sort_by_key(|f| !is_step(Path::new(f)));
    all
}

/// The files of the newest revision become the part's, in place of those of earlier ones. What else it is linked to stays.
fn release(p: &mut Project, d: &Design, kinds: &[Kind], world: &impl World) -> Res<Vec<String>> {
    let Some((last, earlier)) = d.revisions.split_last() else { return Ok(vec![]) };
    let files = shown(last);
    let old = |file: &str| earlier.iter().any(|r| r.files.iter().any(|f| f.file == file)) && !last.files.iter().any(|f| f.file == file);
    let part = part_mut(p, &d.part)?;
    let had = std::mem::take(&mut part.design_files);
    for file in &files {
        let mut parts = had.iter().find(|f| f.file == *file).map(|f| f.parts.clone()).unwrap_or_default();
        // A print is found by the names of what is printed.
        if kinds.contains(&Kind::Print) && is_step(Path::new(file)) {
            let names = world.names_in(file);
            if parts.is_empty() || !parts.iter().all(|p| names.iter().any(|n| n.starts_with(p.as_str()))) {
                parts = Vec::new();
                for n in names.into_iter().filter(|n| !n.is_empty()) {
                    if !parts.contains(&n) {
                        parts.push(n);
                    }
                }
            }
        }
        part.design_files.push(DesignFile { file: file.to_string(), parts });
    }
    part.design_files.extend(had.into_iter().filter(|f| !files.contains(&f.file.as_str()) && !old(&f.file)));
    let mut says = vec![format!("Released: the design files of {} are now {}", part.name, files.join(", "))];
    let mut prints = files.iter().filter(|f| f.to_lowercase().ends_with(".3mf"));
    if let (Some(file), None) = (prints.next(), prints.next()) {
        for o in p.orders.iter_mut().filter(|o| o.kind == Some(Kind::Print) && o.makes.as_ref() == Some(&d.part)) {
            if o.file.is_empty() || old(&o.file) {
                o.file = file.to_string();
                says.push(format!("{} {} prints {file}", o.key, o.name));
            }
        }
    }
    Ok(says)
}
