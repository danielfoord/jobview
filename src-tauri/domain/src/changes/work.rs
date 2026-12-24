//! Starting and finishing works orders, and ticking their steps.

use super::Res;
use super::meant::order_mut;
use crate::order::{OrderView, Progress, Status};
use crate::{Project, State};

fn order<'a>(now: &'a State, key: &str) -> Res<&'a OrderView> {
    now.orders.iter().find(|o| o.order.key == key).ok_or_else(|| "There is no such works order.".into())
}

pub(crate) fn start(p: &mut Project, now: &State, key: &str, today: &str) -> Res<()> {
    if order(now, key)?.status != Status::Ready {
        return Err("It isn't ready to start.".into());
    }
    let o = order_mut(p, key)?;
    (o.status, o.started_on, o.done_on) = (Some(Progress::Started), Some(today.into()), None);
    Ok(())
}

pub(crate) fn finish(p: &mut Project, now: &State, key: &str, today: &str) -> Res<()> {
    let o = order(now, key)?;
    if o.status != Status::Started {
        return Err("It hasn't been started.".into());
    }
    if o.order.steps.iter().any(|s| !s.done) {
        return Err("Tick every step first.".into());
    }
    let o = order_mut(p, key)?;
    (o.status, o.done_on) = (Some(Progress::Done), Some(today.into()));
    Ok(())
}

/// Back to not started.
pub(crate) fn reopen(p: &mut Project, now: &State, key: &str) -> Res<()> {
    let o = order(now, key)?;
    if !o.has_begun() {
        return Err("It hasn't been started.".into());
    }
    if let Some(later) = now.orders.iter().find(|l| l.has_begun() && l.order.after.iter().any(|a| a == key)) {
        return Err(format!("Can't undo that: WO-{:03} came after it and has been started.", later.number));
    }
    let o = order_mut(p, key)?;
    (o.status, o.started_on, o.done_on) = (None, None, None);
    Ok(())
}

pub(crate) fn tick(p: &mut Project, now: &State, key: &str, step: &str, done: bool) -> Res<()> {
    if order(now, key)?.status != Status::Started {
        return Err("Start the order first.".into());
    }
    order_mut(p, key)?.steps.iter_mut().find(|s| s.text == step).ok_or("There is no such step.")?.done = done;
    Ok(())
}
