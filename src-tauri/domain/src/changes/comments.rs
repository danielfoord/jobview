//! Changing the comments on a part or a works order.

use super::Res;
use super::meant::{any_part, find_order, order_mut, part_mut, text};
use crate::{Project, State};
use serde::Deserialize;

/// The comments on a works order or a part, in Markdown. All of them: empty removes them.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Comments {
    pub order: Option<String>,
    pub part: Option<String>,
    pub text: String,
    /// Puts the text under what is there.
    pub add: bool,
    /// What they were when the writer began. Refused if somebody else has changed them since.
    pub was: Option<String>,
}

/// All of the comments, or what is to go under them.
pub(crate) fn comment(p: &mut Project, now: &State, c: Comments) -> Res<String> {
    let (title, comments) = match (&c.order, &c.part) {
        (Some(order), None) => {
            let o = find_order(now, order)?;
            (o.title(), &mut order_mut(p, &o.order.key)?.comments)
        }
        (None, Some(part)) => {
            let i = any_part(now, part)?;
            (i.item.name.clone(), &mut part_mut(p, &i.item.key)?.comments)
        }
        _ => return Err("Comments are on a works order or on a part: name one of them.".into()),
    };
    if c.was.is_some_and(|was| text(&was) != *comments) {
        return Err(format!("The comments on {title} were changed meanwhile. Copy what you wrote, and look at them again."));
    }
    let new = text(&c.text);
    if c.add && new.is_empty() {
        return Err("What is to be added?".into());
    }
    let new = if c.add && !comments.is_empty() { format!("{comments}\n\n{new}") } else { new };
    if new == *comments {
        return Err(format!("The comments on {title} say that already."));
    }
    *comments = new;
    let what = if c.add {
        "added to"
    } else if comments.is_empty() {
        "removed"
    } else {
        "changed"
    };
    Ok(format!("Comments on {title} {what}"))
}
