//! A part: a thing that a works order uses, needs or makes.

use crate::Project;
use crate::component::{Fit, OnBoard};
use crate::costs::Cost;
use crate::design::{DesignFile, Disk, ModelView, models_of};
use crate::order::maybe_order;
use crate::source::{self, Source, Sourcing};
use crate::stock::Stock;
use crate::values::{NEAR, POUNDS, above_zero, date, key, one};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    #[serde(deserialize_with = "key")]
    pub key: String,
    pub name: String,
    /// By a works order. It isn't bought.
    #[serde(default)]
    pub made: bool,
    /// A trial piece: made and tested, but not part of the finished thing.
    #[serde(default)]
    pub trial: bool,
    /// One is enough for every order, like a roll of tape.
    #[serde(default)]
    pub shared: bool,
    /// Of filament, such as PLA or PETG. Empty for everything else.
    #[serde(default)]
    pub material: String,
    /// A circuit board without its components.
    #[serde(default)]
    pub bare_board: bool,
    pub category: String,
    /// The maker's part number.
    #[serde(default)]
    pub mpn: String,
    /// Which components on a circuit board it is, if they have no part number there: resistors, or connectors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fits: Vec<Fit>,
    #[serde(default)]
    pub unit: String,
    /// How many come together. Prices are for one pack.
    #[serde(default = "one", deserialize_with = "above_zero")]
    pub pack: f64,
    /// The works order that must be finished before this is bought.
    #[serde(default, deserialize_with = "maybe_order")]
    pub do_not_order_before: Option<String>,
    /// No longer needed, or replaced.
    #[serde(default)]
    pub retired: bool,
    #[serde(default)]
    pub replaced_by: Option<String>,
    /// Markdown.
    #[serde(default)]
    pub comments: String,
    /// Somebody looked for it and found nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub searched: Option<Search>,
    /// Where it can be bought. It is bought from the first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    /// What it looks like: files of the design, by their paths in the repository. The best one is first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub design_files: Vec<DesignFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    #[serde(deserialize_with = "date")]
    pub on: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Serialize)]
pub struct PartView {
    #[serde(flatten)]
    pub part: Part,
    /// In pounds, of the source it is bought from. None if unknown, or quoted in another currency.
    pub price: Option<f64>,
    pub price_date: String,
    pub shop: String,
    pub url: String,
    /// By every order together. For what isn't used up, the most any one needs.
    pub needed: f64,
    pub bought: f64,
    pub arrived: f64,
    /// Here and not yet taken by an order.
    pub free: f64,
    pub packs_to_buy: f64,
    /// The works order that it waits for is finished, or there is none.
    pub released: bool,
    pub cost: Cost,
    /// The project's own first, then those of the design.
    pub models: Vec<ModelView>,
    /// Of a circuit board: what is soldered to it. None if it is no board, or its file can't be read.
    pub on_board: Option<Vec<OnBoard>>,
    /// Where it can be bought. The first is the one it is bought from.
    pub sources: Vec<Source>,
    /// None for what is made.
    pub sourcing: Option<Sourcing>,
    /// When somebody looked for it and found nothing.
    pub searched: Option<Search>,
    /// Still to be bought, and there is no shop and no link.
    pub no_source: bool,
}

impl PartView {
    /// Its price is in another currency.
    pub fn is_foreign(&self) -> bool {
        self.price.is_none() && self.sources.first().is_some_and(|s| s.price.is_some())
    }

    /// What it costs isn't worked out yet: that takes all the parts.
    pub(crate) fn of(part: &Part, project: &Project, disk: &Disk, stock: &Stock) -> Self {
        let mut part = part.clone();
        let (sources, sourcing, searched) = source::of(&mut part);
        let models = models_of(&mut part, project, disk);
        let k = part.key.as_str();
        let (needed, bought) = (stock.needed(k), stock.bought(k));
        let short = needed - bought;
        let packs_to_buy = if part.made || short <= NEAR { 0.0 } else { (short / part.pack - NEAR).ceil() };
        let first = sources.first();
        Self {
            price: first.filter(|s| s.currency == POUNDS).and_then(|s| s.price),
            price_date: first.map(|s| s.checked_on.clone()).unwrap_or_default(),
            shop: first.map(|s| s.shop.clone()).unwrap_or_default(),
            url: first.map(|s| s.url.clone()).unwrap_or_default(),
            needed,
            bought,
            arrived: stock.arrived(k),
            free: stock.free(k),
            packs_to_buy,
            released: part.do_not_order_before.as_ref().is_none_or(|g| stock.is_done(g)),
            cost: Cost::default(),
            models,
            on_board: None,
            no_source: packs_to_buy > 0.0 && matches!(sourcing, Some(Sourcing::NoShop | Sourcing::NothingFound)),
            sources,
            sourcing,
            searched,
            part,
        }
    }
}

/// How far a part is: `State::progress`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PartState {
    ToBuy,
    OnTheWay,
    Here,
    ToMake,
    BeingMade,
    Made,
}

impl std::fmt::Display for PartState {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match self {
            Self::ToBuy => "to buy",
            Self::OnTheWay => "on the way",
            Self::Here => "here",
            Self::ToMake => "to make",
            Self::BeingMade => "being made",
            Self::Made => "made",
        })
    }
}
