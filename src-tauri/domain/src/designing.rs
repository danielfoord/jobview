//! Designing a part: what it has to do, what was learned, and what was decided. How far that is follows from it.

use crate::check::{CheckView, Test, needed};
use crate::design::Disk;
use crate::order::Kind;
use crate::revision::{Revision, Tried, Verdict, lacking};
use crate::values::{checked, some_date};
use serde::{Deserialize, Deserializer, Serialize};

/// `designs/<part>.toml`. The name of the file is the part's key.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    /// The made part that is designed. Not in the file.
    #[serde(default, skip_deserializing)]
    pub part: String,
    #[serde(default)]
    pub requirements: Vec<Requirement>,
    #[serde(default)]
    pub findings: Vec<Finding>,
    #[serde(default)]
    pub decisions: Vec<Decision>,
    /// The versions of its files, the newest last.
    #[serde(default)]
    pub revisions: Vec<Revision>,
}

/// What the part has to do.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    /// `R1`
    #[serde(deserialize_with = "requirement")]
    pub key: String,
    pub text: String,
    /// Where it comes from. Without one it is an assumption.
    #[serde(default)]
    pub source: String,
}

/// Something that the design depends on, and what was learned about it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// `F1`
    #[serde(deserialize_with = "finding")]
    pub key: String,
    pub question: String,
    #[serde(default)]
    pub answer: String,
    /// Where the answer is from.
    #[serde(default)]
    pub source: String,
    /// Somebody looked, and it can't be found.
    #[serde(default)]
    pub not_known: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// `D1`
    #[serde(deserialize_with = "decision")]
    pub key: String,
    pub question: String,
    /// The name of one of the options. Empty while the question is open.
    #[serde(default)]
    pub chosen: String,
    #[serde(default)]
    pub why: String,
    #[serde(default, deserialize_with = "some_date", skip_serializing_if = "Option::is_none")]
    pub decided_on: Option<String>,
    #[serde(default)]
    pub options: Vec<Choice>,
}

/// One way to answer a question.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub name: String,
    /// What speaks for and against it.
    #[serde(default)]
    pub about: String,
}

/// What a requirement, a finding and a decision are numbered with.
pub(crate) const LETTERS: [char; 3] = ['R', 'F', 'D'];

/// The number in `R1`, for the letter R.
pub(crate) fn number_in(key: &str, letter: char) -> Option<u32> {
    let digits = key.strip_prefix(letter)?;
    (!digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok())?
}

fn numbered<'de, D: Deserializer<'de>>(from: D, letter: char) -> Result<String, D::Error> {
    checked(from, |t: &String| number_in(t, letter).is_some(), &format!("that isn't a key here, such as \"{letter}1\""))
}
fn requirement<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    numbered(from, 'R')
}
fn finding<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    numbered(from, 'F')
}
fn decision<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    numbered(from, 'D')
}

/// How far a design is. Not a stage, which groups works orders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
    Requirements,
    Research,
    Decisions,
    Model,
    Checks,
    Review,
    /// The newest revision is approved, and its files are as they were then. The first one can be made and measured.
    Trial,
    /// The trial piece was right, or the user said that none is needed.
    Released,
}

impl Phase {
    /// The user has approved the files as they are.
    pub(crate) fn is_approved(self) -> bool {
        matches!(self, Self::Trial | Self::Released)
    }
}

/// As people read it.
impl std::fmt::Display for Phase {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Self::Requirements => "requirements",
            Self::Research => "research",
            Self::Decisions => "decisions",
            Self::Model => "model",
            Self::Checks => "checks",
            Self::Review => "review",
            Self::Trial => "trial piece",
            Self::Released => "released",
        })
    }
}

#[derive(Debug, Serialize)]
pub struct DesignView {
    #[serde(flatten)]
    pub design: Design,
    pub phase: Phase,
    /// What the phase still needs before it is done, in words.
    pub missing: Vec<String>,
    /// The requirements without a source, by their keys.
    pub assumptions: Vec<String>,
    /// The open questions that have options, by their keys: the user can choose.
    pub to_settle: Vec<String>,
    /// The findings that nobody could answer, by their keys.
    pub not_known: Vec<String>,
    /// The files that aren't as they were in the newest revision, or are gone.
    pub changed: Vec<String>,
    /// What the newest revision lacks for the way that the part is made.
    pub lacks: Vec<&'static str>,
    /// What has to be tested on the newest revision, and how that went.
    pub checks: Vec<CheckView>,
    /// How it is made: the kinds of the orders that make it.
    pub kinds: Vec<Kind>,
    /// The number of the revision that waits for the user.
    pub to_review: Option<u32>,
    /// The number of the revision that waits for its trial piece.
    pub to_try: Option<u32>,
}

impl Finding {
    /// What it still needs. None once it is answered, or known not to be known.
    fn missing(&self) -> Option<String> {
        let what = match (self.answer.is_empty(), self.source.is_empty()) {
            _ if self.not_known => return None,
            (true, _) => "No answer yet",
            (false, true) => "It isn't said where the answer is from",
            (false, false) => return None,
        };
        Some(format!("{} {} {what}", self.key, self.question))
    }
}

impl Decision {
    /// What it still needs. None once it is decided.
    fn missing(&self) -> Option<String> {
        let what = match () {
            () if self.options.is_empty() => "No options yet",
            () if self.chosen.is_empty() => "Nothing chosen yet",
            () if !self.options.iter().any(|o| o.name == self.chosen) => "What is chosen isn't one of the options",
            () if self.why.is_empty() => "It isn't said why that was chosen",
            () => return None,
        };
        Some(format!("{} {} {what}", self.key, self.question))
    }
}

impl Design {
    /// The first phase before the files that isn't done, and what it needs. None if they can be drawn.
    pub(crate) fn unsettled(&self) -> Option<(Phase, Vec<String>)> {
        if self.requirements.is_empty() {
            return Some((Phase::Requirements, vec!["What the part has to do: there is no requirement yet".into()]));
        }
        if self.findings.is_empty() {
            return Some((Phase::Research, vec!["What the design depends on, such as the sizes of what it holds: nothing is listed yet".into()]));
        }
        let open: Vec<_> = self.findings.iter().filter_map(Finding::missing).collect();
        if !open.is_empty() {
            return Some((Phase::Research, open));
        }
        let open: Vec<_> = self.decisions.iter().filter_map(Decision::missing).collect();
        (!open.is_empty()).then_some((Phase::Decisions, open))
    }

    /// The first phase that isn't done, and what it needs.
    fn stands(&self, changed: &[String], lacks: &[&str], checks: &[CheckView]) -> (Phase, Vec<String>) {
        if let Some(open) = self.unsettled() {
            return open;
        }
        let Some(last) = self.revisions.last() else {
            return (Phase::Model, vec![format!("The first revision, with {}", lacks.join(", "))]);
        };
        let n = last.number;
        let untested: Vec<_> = checks.iter().filter_map(CheckView::missing).collect();
        match last.verdict {
            Some(Verdict::SentBack) => (Phase::Model, vec![format!("A new revision: {n} was sent back. {}", last.comment)]),
            _ if last.trial.as_ref().is_some_and(|t| t.outcome == Tried::Failed) => {
                (Phase::Model, vec![format!("A new revision: the trial piece of {n} failed. {}", last.trial.as_ref().map_or("", |t| &t.says))])
            }
            _ if !changed.is_empty() => (Phase::Model, vec![format!("A new revision: since revision {n}, {} changed", changed.join(", "))]),
            _ if !lacks.is_empty() => (Phase::Model, vec![format!("A new revision: {n} lacks {}", lacks.join(", "))]),
            _ if !untested.is_empty() => (Phase::Checks, untested),
            Some(Verdict::Approved) if last.trial.is_some() => (Phase::Released, vec![]),
            Some(Verdict::Approved) => {
                let open: Vec<_> = self.assumed().map(|r| format!("Is it so? {} {}", r.key, r.text)).collect();
                (Phase::Trial, [vec![format!("What came of the trial piece of revision {n}, or the user's word that none is needed")], open].concat())
            }
            None => (Phase::Review, vec![format!("The user's word on revision {n}")]),
        }
    }
}

impl Design {
    /// What nobody has measured or said.
    pub(crate) fn assumed(&self) -> impl Iterator<Item = &Requirement> {
        self.requirements.iter().filter(|r| r.source.is_empty())
    }

    /// When the user last said something of the newest revision.
    pub(crate) fn approved_on(&self) -> &str {
        self.revisions.last().and_then(|r| r.reviewed_on.as_deref()).unwrap_or_default()
    }
}

impl DesignView {
    /// All the files that a revision needs, in words.
    pub fn files(&self) -> Vec<&'static str> {
        lacking(&self.kinds, &[])
    }

    /// All that has to be tested on a revision, if it has a STEP file.
    pub fn tests(&self) -> Vec<Test> {
        needed(&self.kinds, true)
    }

    /// `kinds`: of the orders that make the part.
    pub(crate) fn of(design: &Design, disk: &Disk, kinds: &[Kind]) -> Self {
        let files = design.revisions.last().map_or(&[][..], |r| &r.files);
        let changed: Vec<_> = files.iter().filter(|f| disk.digests.get(&f.file) != Some(&f.digest)).map(|f| f.file.clone()).collect();
        let lacks = lacking(kinds, &files.iter().map(|f| f.file.as_str()).collect::<Vec<_>>());
        let checks = design.revisions.last().map_or(vec![], |r| CheckView::all(&needed(kinds, r.has_step()), &r.checks));
        let (phase, missing) = design.stands(&changed, &lacks, &checks);
        Self {
            phase,
            missing,
            assumptions: design.assumed().map(|r| r.key.clone()).collect(),
            to_settle: design.decisions.iter().filter(|x| x.chosen.is_empty() && !x.options.is_empty()).map(|x| x.key.clone()).collect(),
            not_known: design.findings.iter().filter(|f| f.not_known).map(|f| f.key.clone()).collect(),
            to_review: design.revisions.last().filter(|_| phase == Phase::Review).map(|r| r.number),
            to_try: design.revisions.last().filter(|_| phase == Phase::Trial).map(|r| r.number),
            kinds: kinds.to_vec(),
            changed,
            lacks,
            checks,
            design: design.clone(),
        }
    }
}
