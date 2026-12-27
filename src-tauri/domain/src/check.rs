//! What is tested on a revision before the user looks at it, and who says how that went.

use crate::order::Kind;
use serde::{Deserialize, Serialize};

/// One thing to test. `needed` has which kind of part needs which.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Test {
    Opens,
    Closed,
    Named,
    Fits,
    Electrical,
    DesignRules,
    Components,
    Clear,
    Parts,
}

impl Test {
    pub const ALL: [Self; 9] = [Self::Opens, Self::Closed, Self::Named, Self::Fits, Self::Electrical, Self::DesignRules, Self::Components, Self::Clear, Self::Parts];

    /// Whether JobView can test it, given the printer and KiCad. The rest is up to Claude.
    pub fn is_run_by_jobview(self) -> bool {
        !matches!(self, Self::Clear | Self::Parts)
    }
}

/// What holds if it passes.
impl std::fmt::Display for Test {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Self::Opens => "The STEP file opens without errors",
            Self::Closed => "Its bodies are closed",
            Self::Named => "Each body has a name",
            Self::Fits => "It fits the printer",
            Self::Electrical => "KiCad's electrical rules hold",
            Self::DesignRules => "KiCad's design rules hold",
            Self::Components => "Each component has a part number or a value",
            Self::Clear => "Nothing runs into anything else",
            Self::Parts => "Each name leads to a part",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Passed,
    Failed,
    /// Nobody tested it, or it failed, and there is a reason to go on.
    Assumed,
}

/// Never shown as the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tester {
    /// It ran the test itself.
    JobView,
    /// It says so.
    Claude,
}

/// How a test went on one revision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub test: Test,
    pub outcome: Outcome,
    pub by: Tester,
    /// What was found, how it was tested, or why it is assumed.
    pub says: String,
    /// What JobView found where it failed, if it is assumed all the same.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub despite: String,
}

/// What a test found: what is right, or what is wrong.
pub type Found = Result<String, String>;

impl Check {
    pub(crate) fn tested(test: Test, found: Found) -> Self {
        let (outcome, says) = match found {
            Ok(says) => (Outcome::Passed, says),
            Err(says) => (Outcome::Failed, says),
        };
        Self { test, outcome, by: Tester::JobView, says, despite: String::new() }
    }
}

/// What prints are made on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Printer {
    pub name: String,
    /// How much it can print, in mm: width, depth and height.
    pub size: [f64; 3],
}

impl std::fmt::Display for Printer {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let [w, d, h] = self.size;
        write!(f, "{}, {w} × {d} × {h} mm", self.name)
    }
}

/// What has to be tested for the kinds of the orders that make the part: docs/domain-model.md.
pub(crate) fn needed(kinds: &[Kind], has_step: bool) -> Vec<Test> {
    let of = |kind: &Kind| -> &[Test] {
        match kind {
            Kind::Print => &[Test::Opens, Test::Closed, Test::Named, Test::Fits],
            Kind::Solder => &[Test::Electrical, Test::DesignRules, Test::Components],
            Kind::Assemble => &[Test::Opens, Test::Named, Test::Clear, Test::Parts],
            Kind::Decide | Kind::Design | Kind::Check => &[],
        }
    };
    let mut all: Vec<_> = kinds.iter().flat_map(of).copied().collect();
    // Nobody said yet how it is made.
    if all.is_empty() && has_step {
        all.extend([Test::Opens, Test::Closed, Test::Named]);
    }
    Test::ALL.into_iter().filter(|t| all.contains(t)).collect()
}

/// A test that the newest revision needs, and how it went.
#[derive(Debug, Clone, Serialize)]
pub struct CheckView {
    pub test: Test,
    pub about: String,
    /// None if nobody has tested it yet.
    #[serde(flatten)]
    pub check: Option<Ran>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Ran {
    pub outcome: Outcome,
    pub by: Tester,
    pub says: String,
    pub despite: String,
}

impl CheckView {
    pub(crate) fn all(needed: &[Test], checks: &[Check]) -> Vec<Self> {
        let ran = |t: &Test| checks.iter().find(|c| c.test == *t).map(|c| Ran { outcome: c.outcome, by: c.by, says: c.says.clone(), despite: c.despite.clone() });
        needed.iter().map(|t| Self { test: *t, about: t.to_string(), check: ran(t) }).collect()
    }

    /// Why the user can't look at the revision yet. None if this doesn't stand in the way.
    pub(crate) fn missing(&self) -> Option<String> {
        match &self.check {
            None => Some(format!("{}: not tested yet", self.about)),
            Some(c) if c.outcome == Outcome::Failed => {
                Some(format!("{}: failed, {}. {}", self.about, if c.by == Tester::JobView { "JobView tested it" } else { "says Claude" }, c.says))
            }
            Some(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_needs_its_tests() {
        assert_eq!(needed(&[Kind::Print], true), [Test::Opens, Test::Closed, Test::Named, Test::Fits]);
        assert_eq!(needed(&[Kind::Solder], true).len(), 3, "a board's STEP file is only for looking at");
        assert_eq!(needed(&[Kind::Print, Kind::Assemble], true).len(), 6, "each one once");
        assert_eq!((needed(&[], true).len(), needed(&[], false).len()), (3, 0));
    }

    #[test]
    fn only_what_failed_or_wasnt_tested_is_in_the_way() {
        let check = |outcome, by| Check { test: Test::Opens, outcome, by, says: "x".into(), despite: String::new() };
        let missing = |checks: &[Check]| CheckView::all(&[Test::Opens], checks)[0].missing();
        assert!(missing(&[]).unwrap().contains("not tested yet"));
        assert!(missing(&[check(Outcome::Failed, Tester::JobView)]).unwrap().contains("JobView tested it"));
        assert!(missing(&[check(Outcome::Failed, Tester::Claude)]).unwrap().contains("says Claude"));
        assert!(missing(&[check(Outcome::Assumed, Tester::Claude)]).is_none() && missing(&[check(Outcome::Passed, Tester::Claude)]).is_none());
    }
}
