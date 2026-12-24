//! From a file that somebody has open in another program to the part or works order that it is.

use jobview_domain::{ItemView, OrderView, State};
use std::fs::canonicalize;
use std::path::Path;

pub trait Find {
    /// The part that a name in a file is, such as a body in a STEP file. If several are, the smallest: a print rather
    /// than the assembly it goes into.
    fn part_of(&self, file: &Path, name: &str) -> Option<&ItemView>;

    /// The works order that a file is of, such as the print file on a printer. The first, if there are several.
    fn order_of(&self, file: &Path) -> Option<&OrderView>;
}

impl Find for State {
    fn part_of(&self, file: &Path, name: &str) -> Option<&ItemView> {
        let file = canonicalize(file).ok()?;
        self.part_called(name, |m| m.path.as_ref().is_some_and(|p| canonicalize(p).is_ok_and(|p| p == file)))
    }

    fn order_of(&self, file: &Path) -> Option<&OrderView> {
        let file = canonicalize(file).ok()?;
        let is_it = |o: &&OrderView| !o.order.source.is_empty() && canonicalize(Path::new(&self.design).join(&o.order.source)).is_ok_and(|p| p == file);
        self.orders.iter().find(is_it)
    }
}
