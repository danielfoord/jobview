//! The words and rules of JobView, as `docs/domain-model.md` has them: parts, works orders and purchases, how far each is,
//! what it costs, and what is wrong.
//!
//! Nothing here reads or writes a file, or knows of TOML, windows or Claude Code. Whoever uses it brings a `Project` and a
//! `Disk`, which says what is known of the files, and gets a `State`. A `Change` to it is allowed or refused here too. The test `the_domain_stands_alone` sees to that.

mod bill;
mod changes;
mod check;
mod component;
mod costs;
mod design;
mod designing;
mod order;
mod part;
mod project;
mod purchase;
mod revision;
mod rules;
mod source;
mod state;
mod stock;
mod values;

pub use bill::Line;
pub use changes::{
    Bought, Change, Changed, Comments, DesignEdit, Edit, Measured, ModelRef, Need, NewOrder, NewPart, OrderChange, PartChange, Quote, Res, Use, World, find_order, find_part,
};
pub use check::{Check, CheckView, Found, Outcome, Printer, Ran, Test, Tester};
pub use component::{Component, Fit, OnBoard};
pub use costs::{Cost, Money};
pub use design::{DesignFile, Disk, ModelFile, ModelView, OnDisk, is_kicad, is_model, is_print, is_step};
pub use designing::{Choice, Decision, Design, DesignView, Finding, Phase, Requirement};
pub use order::{Kind, Order, OrderView, Progress, Status, Step, Wait, number_of, order_key};
pub use part::{Part, PartState, PartView, Search};
pub use project::{About, Project};
pub use purchase::Purchase;
pub use revision::{Kept, Revision, Trial, Tried, Verdict};
pub use rules::{CORRECT_IT, Problem};
pub use source::{Source, Sourcing, leads_somewhere, quoted};
pub use state::State;
pub use values::{NEAR, POUNDS, Quantities, digest, ids, is_currency, is_date, is_key, is_link, new_key};
