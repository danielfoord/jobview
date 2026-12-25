//! What is soldered to a circuit board, and which part each is.

use crate::part::{Part, PartView};
use serde::{Deserialize, Serialize};

/// Which components without a part number a part is for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    /// As KiCad has it, such as `10k`. Empty for any: the value of a connector is often what it is for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub value: String,
    /// With its library, such as `Resistor_SMD:R_0603_1608Metric`.
    pub footprint: String,
}

impl std::fmt::Display for Fit {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}{}{}", self.value, if self.value.is_empty() { "" } else { " " }, self.footprint)
    }
}

/// One on a board, as its file has it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Component {
    /// Such as `U3`.
    pub reference: String,
    pub value: String,
    pub footprint: String,
    /// The maker's part number. Empty if the board doesn't say.
    pub mpn: String,
}

/// The components of a board that are the same part, or that nobody knows and look the same.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OnBoard {
    pub references: Vec<String>,
    /// Of the first.
    pub value: String,
    pub footprint: String,
    pub mpn: String,
    /// The keys of the parts that it can be. One if all is well, none if it isn't known.
    pub parts: Vec<String>,
}

/// The parts that a component can be: those with its part number, or else those that fit its value and footprint, or else
/// those that fit the footprint whatever the value.
pub(crate) fn parts_for<'a>(parts: &'a [PartView], c: &Component) -> Vec<&'a PartView> {
    let of = |is: &dyn Fn(&Part) -> bool| parts.iter().filter(|i| !i.part.retired && !i.part.made && is(&i.part)).collect::<Vec<_>>();
    let fits = |value: &str| of(&|p| p.fits.iter().any(|f| f.value == value && f.footprint == c.footprint));
    let by_number = if c.mpn.is_empty() { vec![] } else { of(&|p| p.mpn.eq_ignore_ascii_case(&c.mpn)) };
    let mut ways = [by_number, if c.value.is_empty() { vec![] } else { fits(&c.value) }, fits("")].into_iter();
    ways.find(|w| !w.is_empty()).unwrap_or_default()
}

pub(crate) fn on_board(parts: &[PartView], components: &[Component]) -> Vec<OnBoard> {
    let mut all: Vec<OnBoard> = Vec::new();
    for c in components {
        let is: Vec<_> = parts_for(parts, c).iter().map(|i| i.part.key.clone()).collect();
        let same = |o: &&mut OnBoard| o.parts == is && (!is.is_empty() || (o.mpn == c.mpn && o.footprint == c.footprint && (!c.mpn.is_empty() || o.value == c.value)));
        match all.iter_mut().find(same) {
            Some(o) => o.references.push(c.reference.clone()),
            None => all.push(OnBoard { references: vec![c.reference.clone()], value: c.value.clone(), footprint: c.footprint.clone(), mpn: c.mpn.clone(), parts: is }),
        }
    }
    for o in &mut all {
        o.references.sort_by_key(|r| by_number(r));
    }
    all.sort_by_key(|o| o.references.first().map(|r| by_number(r)));
    all
}

/// R2 comes before R10.
fn by_number(reference: &str) -> (String, u64, String) {
    let name = reference.trim_end_matches(|c: char| c.is_ascii_digit());
    (name.into(), reference[name.len()..].parse().unwrap_or(0), reference.into())
}
