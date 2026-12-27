//! Changing what a design is based on: its requirements, findings and decisions.

use super::meant::{any_part, filled, live_part};
use super::trials::{self, Measured};
use super::{Res, World, revisions};
use crate::check::{Outcome, Printer, Test};
use crate::designing::{Choice, Decision, Design, Finding, LETTERS, Requirement, number_in};
use crate::order::Kind;
use crate::revision::Tried;
use crate::{Project, State};
use serde::Deserialize;

/// What is given changes, and the rest stays. An empty text takes away what may be missing.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum DesignEdit {
    AddRequirement {
        text: String,
        source: Option<String>,
    },
    ChangeRequirement {
        requirement: String,
        text: Option<String>,
        source: Option<String>,
    },
    AddFinding {
        question: String,
        answer: Option<String>,
        source: Option<String>,
        not_known: Option<bool>,
    },
    ChangeFinding {
        finding: String,
        question: Option<String>,
        answer: Option<String>,
        source: Option<String>,
        not_known: Option<bool>,
    },
    AddDecision {
        question: String,
        options: Option<Vec<Choice>>,
    },
    /// Only while it is open.
    ChangeDecision {
        decision: String,
        question: Option<String>,
        /// All of them.
        options: Option<Vec<Choice>>,
    },
    Decide {
        decision: String,
        chosen: String,
        why: String,
    },
    /// The question is open again.
    Reopen {
        decision: String,
    },
    /// The files as they are now, for the user to look at.
    AddRevision {
        /// What changed, and why.
        what: String,
        /// All of them, by their paths in the design.
        files: Vec<String>,
    },
    /// JobView runs again what it can test itself on the newest revision.
    RunChecks {},
    /// How a test went that JobView can't run, or why one is assumed.
    ReportCheck {
        test: Test,
        outcome: Outcome,
        /// How it was tested and what came of it, or why it is assumed.
        says: String,
    },
    /// What came of the first one that was made from the approved revision, or that the user wants none.
    RecordTrial {
        outcome: Tried,
        /// What was measured and seen, or why none is needed.
        says: String,
        /// The assumptions and open findings that it settles.
        measured: Option<Vec<Measured>>,
    },
    /// Takes out a requirement, a finding or a decision that was a mistake.
    Remove {
        key: String,
    },
}

/// A design with nothing in it yet.
pub(crate) fn start(p: &mut Project, now: &State, part: &str) -> Res<String> {
    let part = &live_part(now, part)?.part;
    if !part.made {
        return Err(format!("{} is bought, so there is nothing to design. A design is for a part that is made.", part.name));
    }
    if p.designs.iter().any(|d| d.part == part.key) {
        return Err(format!("{} has a design already.", part.name));
    }
    p.designs.push(Design { part: part.key.clone(), ..Default::default() });
    p.designs.sort_by(|a, b| a.part.cmp(&b.part));
    Ok(format!("{}: design started", part.name))
}

/// One after the other, all of them or none. Says what each did.
pub(crate) fn change_all(p: &mut Project, now: &State, part: &str, changes: Vec<DesignEdit>, world: &impl World) -> Res<Vec<String>> {
    let part = &any_part(now, part)?.part;
    let was = p.designs.iter().find(|d| d.part == part.key).cloned().unwrap_or_default();
    let kinds: Vec<_> = now.makers(&part.key).filter_map(|o| o.order.kind).collect();
    let printer = p.about.printer.clone();
    let design = p.designs.iter_mut().find(|d| d.part == part.key).ok_or_else(|| format!("{} has no design yet. Start one first.", part.name))?;
    let of = changes.len();
    if of == 0 {
        return Err("What is to change?".into());
    }
    let numbered = |n: usize, e: String| if of == 1 { e } else { format!("Change {} of {of}: {e}", n + 1) };
    // A number that this call took away isn't given to something else in it.
    let mut last = LETTERS.map(|l| keys(design).filter_map(|k| number_in(k, l)).max().unwrap_or(0));
    let making = Making { kinds: &kinds, printer: printer.as_ref() };
    let says: Res<Vec<_>> = changes.into_iter().enumerate().map(|(n, c)| change(design, c, &mut last, &making, world).map_err(|e| numbered(n, e))).collect();
    let is = design.clone();
    Ok([says?, trials::follow(p, now, &was, &is, &kinds, world)?].concat())
}

fn keys(d: &Design) -> impl Iterator<Item = &str> {
    let requirements = d.requirements.iter().map(|r| r.key.as_str());
    requirements.chain(d.findings.iter().map(|f| f.key.as_str())).chain(d.decisions.iter().map(|x| x.key.as_str()))
}

/// How the part is made.
pub(crate) struct Making<'a> {
    /// Of the orders that make it.
    pub kinds: &'a [Kind],
    pub printer: Option<&'a Printer>,
}

fn change(d: &mut Design, change: DesignEdit, last: &mut [u32; 3], making: &Making, world: &impl World) -> Res<String> {
    let mut next = |of: usize| {
        last[of] += 1;
        format!("{}{}", LETTERS[of], last[of])
    };
    match change {
        DesignEdit::AddRequirement { text, source } => {
            let new = Requirement { key: next(0), text: filled(&text, "What the part has to do")?, source: trimmed(source) };
            let says = format!("{} added: {}{}", new.key, new.text, from(&new.source));
            d.requirements.push(new);
            Ok(says)
        }
        DesignEdit::ChangeRequirement { requirement, text, source } => {
            let r = d.requirements.iter_mut().find(|r| is(&r.key, &requirement)).ok_or_else(|| none("requirement", &requirement))?;
            let was = r.clone();
            if let Some(text) = text {
                r.text = filled(&text, "What the part has to do")?;
            }
            if let Some(source) = source {
                r.source = source.trim().into();
            }
            differs(*r != was, &r.key)?;
            Ok(format!("{}: {}{}", r.key, r.text, from(&r.source)))
        }
        DesignEdit::AddFinding { question, answer, source, not_known } => {
            let new = Finding {
                key: next(1),
                question: filled(&question, "What was to be found out")?,
                answer: trimmed(answer),
                source: trimmed(source),
                not_known: not_known.unwrap_or(false),
            };
            let says = format!("{} added: {}", new.key, told(&new)?);
            d.findings.push(new);
            Ok(says)
        }
        DesignEdit::ChangeFinding { finding, question, answer, source, not_known } => {
            let f = d.findings.iter_mut().find(|f| is(&f.key, &finding)).ok_or_else(|| none("finding", &finding))?;
            let was = f.clone();
            if let Some(question) = question {
                f.question = filled(&question, "What was to be found out")?;
            }
            if let Some(answer) = answer {
                f.answer = answer.trim().into();
                // Answered after all.
                f.not_known &= f.answer.is_empty();
            }
            if let Some(source) = source {
                f.source = source.trim().into();
            }
            f.not_known = not_known.unwrap_or(f.not_known);
            differs(*f != was, &f.key)?;
            Ok(format!("{}: {}", f.key, told(f)?))
        }
        DesignEdit::AddDecision { question, options } => {
            let new = Decision { key: next(2), question: filled(&question, "The question")?, options: choices(options.unwrap_or_default())?, ..Default::default() };
            let says = format!("{} added: {}{}", new.key, new.question, between(&new.options));
            d.decisions.push(new);
            Ok(says)
        }
        DesignEdit::ChangeDecision { decision, question, options } => {
            let x = decision_mut(d, &decision)?;
            if !x.chosen.is_empty() {
                return Err(format!("{} is decided: {}. Reopen it first.", x.key, x.chosen));
            }
            let was = x.clone();
            if let Some(question) = question {
                x.question = filled(&question, "The question")?;
            }
            if let Some(options) = options {
                x.options = choices(options)?;
            }
            differs(*x != was, &x.key)?;
            Ok(format!("{}: {}{}", x.key, x.question, between(&x.options)))
        }
        DesignEdit::Decide { decision, chosen, why } => {
            let x = decision_mut(d, &decision)?;
            if !x.chosen.is_empty() {
                return Err(format!("{} is decided: {}. Reopen it first.", x.key, x.chosen));
            }
            let asked = chosen.trim().to_lowercase();
            let Some(option) = x.options.iter().find(|o| o.name.to_lowercase() == asked) else {
                return Err(format!("“{}” isn't an option of {}{}.", chosen.trim(), x.key, between(&x.options)));
            };
            let why = filled(&why, "Why it was chosen")?;
            (x.chosen, x.why, x.decided_on) = (option.name.clone(), why, Some(world.today()));
            Ok(format!("{} decided: {} {}", x.key, x.question, x.chosen))
        }
        DesignEdit::Reopen { decision } => {
            let x = decision_mut(d, &decision)?;
            if x.chosen.is_empty() {
                return Err(format!("{} is open already.", x.key));
            }
            let was = std::mem::take(&mut x.chosen);
            (x.why, x.decided_on) = (String::new(), None);
            Ok(format!("{} is open again: {} It was {was}.", x.key, x.question))
        }
        DesignEdit::AddRevision { what, files } => revisions::add(d, &what, &files, making, world),
        DesignEdit::RunChecks {} => revisions::run_checks(d, making, world),
        DesignEdit::ReportCheck { test, outcome, says } => revisions::report(d, test, outcome, &says, making, world),
        DesignEdit::RecordTrial { outcome, says, measured } => trials::record(d, outcome, &says, measured.unwrap_or_default(), making, world),
        DesignEdit::Remove { key } => {
            let Some(key) = keys(d).find(|k| is(k, &key)).map(String::from) else {
                return Err(format!("There is no {} in this design.", key.trim()));
            };
            d.requirements.retain(|r| r.key != key);
            d.findings.retain(|f| f.key != key);
            d.decisions.retain(|x| x.key != key);
            Ok(format!("{key} removed"))
        }
    }
}

fn is(key: &str, asked: &str) -> bool {
    key.eq_ignore_ascii_case(asked.trim())
}

fn none(what: &str, asked: &str) -> String {
    format!("There is no {what} {} in this design.", asked.trim())
}

fn differs(it_does: bool, key: &str) -> Res<()> {
    if it_does { Ok(()) } else { Err(format!("{key} says that already.")) }
}

fn trimmed(text: Option<String>) -> String {
    text.unwrap_or_default().trim().into()
}

fn decision_mut<'a>(d: &'a mut Design, asked: &str) -> Res<&'a mut Decision> {
    d.decisions.iter_mut().find(|x| is(&x.key, asked)).ok_or_else(|| none("decision", asked))
}

fn from(source: &str) -> String {
    if source.is_empty() { ", an assumption".into() } else { format!(", from {source}") }
}

/// What a finding says, or why it can't.
fn told(f: &Finding) -> Res<String> {
    match (f.answer.is_empty(), f.source.is_empty()) {
        (false, _) if f.not_known => Err("It has an answer, so it can't be marked as not known.".into()),
        (false, true) => Err("Where is the answer from? Without a source it isn't a finding.".into()),
        (false, false) => Ok(format!("{} {}, from {}", f.question, f.answer, f.source)),
        (true, _) if f.not_known => Ok(format!("{} Not known", f.question)),
        (true, _) => Ok(format!("{} To be found out", f.question)),
    }
}

fn between(options: &[Choice]) -> String {
    if options.is_empty() { String::new() } else { format!(" ({})", options.iter().map(|o| o.name.as_str()).collect::<Vec<_>>().join(", ")) }
}

fn choices(given: Vec<Choice>) -> Res<Vec<Choice>> {
    let mut all: Vec<Choice> = Vec::new();
    for o in given {
        let name = filled(&o.name, "The name of an option")?;
        if all.iter().any(|x| x.name.to_lowercase() == name.to_lowercase()) {
            return Err(format!("The option “{name}” is there twice."));
        }
        all.push(Choice { name, about: o.about.trim().into() });
    }
    Ok(all)
}
