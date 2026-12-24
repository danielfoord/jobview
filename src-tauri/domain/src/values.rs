//! What a value may be, whether it comes from a file or from somebody who changes the list.

use indexmap::IndexMap;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// How many of each part, by its key.
pub type Quantities = IndexMap<String, f64>;

pub const POUNDS: &str = "GBP";

/// Quantities that differ by less are the same.
pub const NEAR: f64 = 1e-6;

/// It names a folder in `models`, on every system. So it can't lead anywhere else either.
pub fn is_key(key: &str) -> bool {
    let stem = key.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let numbered = |of: &str| stem.strip_prefix(of).is_some_and(|n| n.len() == 1 && n != "0" && n.as_bytes()[0].is_ascii_digit());
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT");
    !key.is_empty()
        && key.chars().count() <= 100
        && key.len() <= 240
        && !key.contains(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        && !key.starts_with(['.', ' '])
        && !key.ends_with(['.', ' '])
        && !reserved
}

/// `YYYY-MM-DD`, and a day that there is.
pub fn is_date(text: &str) -> bool {
    text.len() == 10 && chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok()
}

pub fn is_link(url: &str) -> bool {
    url.starts_with("https://") && !url.contains(|c: char| c.is_control() || c.is_whitespace())
}

pub fn is_currency(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase())
}

pub(crate) fn one() -> f64 {
    1.0
}

pub(crate) fn pounds() -> String {
    POUNDS.into()
}

pub(crate) fn checked<'de, D: Deserializer<'de>, T: Deserialize<'de>>(from: D, fits: impl Fn(&T) -> bool, what: &str) -> Result<T, D::Error> {
    let value = T::deserialize(from)?;
    if fits(&value) { Ok(value) } else { Err(D::Error::custom(what)) }
}

const NO_KEY: &str = "that isn't a key: it can't be empty or longer than 100 characters, start with a dot or a space, end with one, or have any of < > : \" / \\ | ? * in it";
const NO_DATE: &str = "that isn't a date, such as \"2027-01-31\"";

pub(crate) fn key<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |t: &String| is_key(t), NO_KEY)
}
pub(crate) fn above_zero<'de, D: Deserializer<'de>>(from: D) -> Result<f64, D::Error> {
    checked(from, |v: &f64| v.is_finite() && *v > 0.0, "that must be more than 0")
}
pub(crate) fn maybe_amount<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f64>, D::Error> {
    checked(from, |v: &f64| v.is_finite() && *v >= 0.0, "that isn't an amount of money").map(Some)
}
pub(crate) fn link<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |t: &String| t.is_empty() || is_link(t), "a link must start with https:// and have no spaces")
}
pub(crate) fn currency<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |t: &String| is_currency(t), "a currency is three capital letters, such as \"USD\"")
}
pub(crate) fn date<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |t: &String| is_date(t), NO_DATE)
}
pub(crate) fn maybe_date<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |t: &String| t.is_empty() || is_date(t), NO_DATE)
}
pub(crate) fn some_date<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    date(from).map(Some)
}
pub(crate) fn quantities<'de, D: Deserializer<'de>>(from: D) -> Result<Quantities, D::Error> {
    let all = Quantities::deserialize(from)?;
    match all.iter().find(|(k, q)| !is_key(k) || !(q.is_finite() && **q > 0.0)) {
        Some((k, _)) if !is_key(k) => Err(D::Error::custom(format!("`{k}`: {NO_KEY}"))),
        Some((k, _)) => Err(D::Error::custom(format!("the quantity of `{k}` must be more than 0"))),
        None => Ok(all),
    }
}
/// A path in the repository, and not out of it.
pub(crate) fn inside<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    use std::path::Component;
    let fits = |t: &String| !t.is_empty() && !t.contains([':', '\\']) && Path::new(t).components().all(|c| matches!(c, Component::Normal(_)));
    checked(from, fits, "write a file of the design by its path in the repository, like panel/face.step")
}

/// The same for the same text in every version of JobView. Small enough for a number in JavaScript.
pub fn digest(text: &str) -> i64 {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    ((hash ^ (hash >> 53)) & ((1 << 53) - 1)).max(1) as i64
}

/// A number for each that comes from what it says, so that a page that is behind can't mean another one.
pub fn ids<T: Serialize>(of: &str, all: &[T]) -> Vec<i64> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    all.iter()
        .map(|one| {
            let text = format!("{of} {}", serde_json::to_string(one).expect("plain data"));
            let n = seen.entry(text.clone()).and_modify(|n| *n += 1).or_insert(0);
            digest(&format!("{text} {n}"))
        })
        .collect()
}

/// A key for something new, from its name.
pub fn new_key(name: &str, taken: &HashSet<String>) -> String {
    let words: Vec<_> = name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(6).map(String::from).collect();
    let slug: String = if words.is_empty() { "part".into() } else { words.join("-").chars().take(60).collect() };
    let with = |n: usize| if n == 1 { slug.clone() } else { format!("{slug}-{n}") };
    (1..).map(with).find(|k| is_key(k) && !taken.contains(k)).expect("there is always another number")
}
