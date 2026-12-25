//! Designing a part: what it has to do, what was learned, and what was decided. How far that is follows from it.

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
}

/// As people read it.
impl std::fmt::Display for Phase {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Self::Requirements => "requirements",
            Self::Research => "research",
            Self::Decisions => "decisions",
            Self::Model => "model",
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
    /// The first phase that isn't done, and what it needs.
    fn stands(&self) -> (Phase, Vec<String>) {
        if self.requirements.is_empty() {
            return (Phase::Requirements, vec!["What the part has to do: there is no requirement yet".into()]);
        }
        if self.findings.is_empty() {
            return (Phase::Research, vec!["What the design depends on, such as the sizes of what it holds: nothing is listed yet".into()]);
        }
        let open: Vec<_> = self.findings.iter().filter_map(Finding::missing).collect();
        if !open.is_empty() {
            return (Phase::Research, open);
        }
        let open: Vec<_> = self.decisions.iter().filter_map(Decision::missing).collect();
        if !open.is_empty() {
            return (Phase::Decisions, open);
        }
        (Phase::Model, vec!["The design files".into()])
    }
}

impl DesignView {
    pub(crate) fn of(design: &Design) -> Self {
        let (phase, missing) = design.stands();
        Self {
            phase,
            missing,
            assumptions: design.requirements.iter().filter(|r| r.source.is_empty()).map(|r| r.key.clone()).collect(),
            to_settle: design.decisions.iter().filter(|x| x.chosen.is_empty() && !x.options.is_empty()).map(|x| x.key.clone()).collect(),
            not_known: design.findings.iter().filter(|f| f.not_known).map(|f| f.key.clone()).collect(),
            design: design.clone(),
        }
    }
}
