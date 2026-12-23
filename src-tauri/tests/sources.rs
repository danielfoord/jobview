//! Where parts can be bought: several sources, none at all, and prices in other currencies.

use jobview_lib::plan::{Item, Snapshot};
use jobview_lib::store::{Change, ItemView, Quote, Sourcing, State, Store, export};

const SHOP: &str = "https://example.com/part";

fn project() -> Snapshot {
    jobview_lib::project().unwrap()
}

fn store() -> Store {
    let mut s = Store::in_memory().unwrap();
    s.load(&project()).unwrap();
    s
}

/// A part to buy that the plan gives no source for, and one with a shop and a price.
fn bare() -> String {
    find(|i| !i.made && i.supplier.is_empty() && i.url.is_empty() && i.price.is_none())
}

fn listed() -> String {
    find(|i| !i.made && !i.supplier.is_empty() && i.price.is_some())
}

fn find(fits: impl Fn(&Item) -> bool) -> String {
    let s = store().state().unwrap();
    s.items.iter().find(|i| i.packs_to_buy > 0.0 && fits(&i.item)).unwrap().item.key.clone()
}

fn item<'a>(s: &'a State, key: &str) -> &'a ItemView {
    s.items.iter().find(|i| i.item.key == key).unwrap()
}

fn quote(shop: &str, url: &str, price: Option<f64>, currency: &str) -> Quote {
    Quote { shop: shop.into(), url: url.into(), price, currency: currency.into() }
}

fn add(key: &str, quote: Quote) -> Change {
    Change::Source { item: key.into(), id: None, quote, first: false }
}

#[test]
fn a_part_without_a_shop_or_link_is_flagged_with_its_orders() {
    let key = bare();
    let mut s = store();
    let now = s.state().unwrap();
    assert!(item(&now, &key).no_source);
    assert_eq!(item(&now, &key).sourcing, Some(Sourcing::NoShop));
    assert_eq!(now.no_source, now.items.iter().filter(|i| i.no_source).count());
    let uses = |s: &State| s.orders.iter().filter(|o| o.order.parts.contains_key(&key) || o.order.needs.contains_key(&key)).map(|o| o.no_source.contains(&key)).collect::<Vec<_>>();
    assert!(!uses(&now).is_empty() && uses(&now).iter().all(|flagged| *flagged));
    assert!(now.items.iter().filter(|i| i.item.made).all(|i| !i.no_source && i.sourcing.is_none()));

    // Only a price doesn't say where to go.
    let after = s.change(add(&key, quote("", "", Some(3.0), ""))).unwrap();
    assert!(item(&after, &key).no_source);
    let after = s.change(add(&key, quote("Shop", "", None, ""))).unwrap();
    assert_eq!((item(&after, &key).sourcing, item(&after, &key).no_source), (Some(Sourcing::NoLink), false));
    assert_eq!(after.no_source, now.no_source - 1);
    assert!(uses(&after).iter().all(|flagged| !flagged));
    let after = s.change(add(&key, quote("", SHOP, None, ""))).unwrap();
    assert_eq!(item(&after, &key).sourcing, Some(Sourcing::Found));
}

#[test]
fn a_shop_and_link_without_a_price_leave_the_price_unknown() {
    let key = bare();
    let mut s = store();
    let before = s.state().unwrap().money;
    let now = s.change(add(&key, quote(" Shop ", SHOP, None, ""))).unwrap();
    let i = &item(&now, &key).item;
    assert_eq!((i.price, i.supplier.as_str(), i.url.as_str()), (None, "Shop", SHOP));
    assert_eq!((now.money.unpriced, now.money.to_spend), (before.unpriced, before.to_spend));
}

#[test]
fn another_currency_is_never_in_a_total() {
    let key = listed();
    let mut s = store();
    let before = s.state().unwrap();
    let was = item(&before, &key);
    let (cost, packs, id) = (was.item.price.unwrap() * was.packs_to_buy, was.packs_to_buy, was.sources[0].id);
    let now = s.change(Change::Source { item: key.clone(), id: Some(id), quote: quote("Shop", SHOP, Some(1000.0), "usd"), first: false }).unwrap();
    let i = item(&now, &key);
    assert_eq!((i.sources[0].price, i.sources[0].currency.as_str()), (Some(1000.0), "USD"), "shown as quoted");
    assert_eq!((i.item.price, i.packs_to_buy), (None, packs));
    assert!((before.money.to_spend - cost - now.money.to_spend).abs() < 1e-6, "{} {}", before.money.to_spend, now.money.to_spend);
    assert_eq!((now.money.foreign, now.money.unpriced), (1, before.money.unpriced));
    assert!(!now.money.to_spend_complete);
    assert_eq!((i.cost.known, i.cost.foreign, i.cost.unpriced), (0.0, 1, 0));
    let whole = item(&now, &now.root).cost;
    assert_eq!((whole.foreign, whole.unpriced), (1, item(&before, &before.root).cost.unpriced));
    assert!(whole.known < item(&before, &before.root).cost.known);

    let text = export(&now, "buying").unwrap();
    let row = csv::Reader::from_reader(text.as_bytes()).deserialize::<std::collections::HashMap<String, String>>().map(Result::unwrap).find(|r| r["Part"] == i.item.name).unwrap();
    assert_eq!((row["Price a pack"].as_str(), row["Cost"].as_str(), row["Price in another currency"].as_str()), ("", "", "1000.00 USD"));

    // A second source in pounds counts once it is the one to buy from.
    let now = s.change(add(&key, quote("Other", SHOP, Some(5.0), "GBP"))).unwrap();
    assert_eq!((item(&now, &key).item.price, now.money.foreign), (None, 1));
    let second = item(&now, &key).sources[1].id;
    let now = s.change(Change::PreferSource { item: key.clone(), id: second }).unwrap();
    assert_eq!((item(&now, &key).item.price, item(&now, &key).item.supplier.as_str(), now.money.foreign), (Some(5.0), "Other", 0));
}

#[test]
fn a_part_can_have_several_sources() {
    let key = listed();
    let mut s = store();
    let old = item(&s.state().unwrap(), &key).item.clone();
    let now = s.change(add(&key, quote("Second", SHOP, Some(9.0), ""))).unwrap();
    let i = item(&now, &key);
    assert_eq!((i.item.price, &i.item.supplier, &i.item.price_date), (old.price, &old.supplier, &old.price_date), "the first stays as the plan has it");
    assert_eq!(i.sources.len(), 2);
    // A newer plan leaves the user's own list of sources alone.
    let mut plan = project();
    plan.items.iter_mut().find(|i| i.key == key).unwrap().price = Some(77.0);
    s.load(&plan).unwrap();
    let now = s.change(Change::Plan { take: true }).unwrap();
    assert_eq!(item(&now, &key).item.price, old.price);

    // The first ran out.
    let ids: Vec<_> = item(&now, &key).sources.iter().map(|s| s.id).collect();
    let now = s.change(Change::RemoveSource { item: key.clone(), id: ids[0] }).unwrap();
    assert_eq!((item(&now, &key).item.price, item(&now, &key).item.supplier.as_str()), (Some(9.0), "Second"));
    assert!(s.change(Change::RemoveSource { item: key.clone(), id: ids[0] }).is_err());
    assert!(s.change(Change::PreferSource { item: bare(), id: ids[1] }).is_err(), "of another part");
    let now = s.change(Change::RemoveSource { item: key.clone(), id: ids[1] }).unwrap();
    assert!(item(&now, &key).sources.is_empty() && item(&now, &key).no_source, "the plan's doesn't come back by itself");
}

#[test]
fn searched_and_nothing_found_is_not_the_same_as_not_searched() {
    let key = bare();
    let mut s = store();
    let searched = |note: Option<&str>| Change::Searched { item: key.clone(), note: note.map(Into::into) };
    let now = s.change(searched(Some("Two shops, only sold by the thousand"))).unwrap();
    let i = item(&now, &key);
    assert_eq!((i.sourcing, i.no_source), (Some(Sourcing::NothingFound), true));
    assert_eq!(i.searched.as_ref().unwrap().note, "Two shops, only sold by the thousand");
    assert_eq!(i.searched.as_ref().unwrap().on, s.today().unwrap());
    let now = s.change(searched(None)).unwrap();
    assert_eq!(item(&now, &key).sourcing, Some(Sourcing::NoShop));
    s.change(searched(Some(""))).unwrap();
    let now = s.change(add(&key, quote("Shop", "", None, ""))).unwrap();
    assert_eq!((item(&now, &key).sourcing, &item(&now, &key).searched), (Some(Sourcing::NoLink), &None), "it was found after all");
    assert!(s.change(searched(Some("again"))).unwrap_err().contains("has a source"));
}

#[test]
fn what_a_newer_plan_finds_is_shown_though_the_user_found_nothing() {
    let key = bare();
    let mut s = store();
    s.change(Change::Searched { item: key.clone(), note: Some("Nothing".into()) }).unwrap();
    let mut plan = project();
    plan.items.iter_mut().find(|i| i.key == key).unwrap().url = SHOP.into();
    s.load(&plan).unwrap();
    let now = s.change(Change::Plan { take: true }).unwrap();
    assert_eq!((item(&now, &key).sourcing, &item(&now, &key).searched), (Some(Sourcing::Found), &None));
}

#[test]
fn setting_a_price_works_as_before() {
    let key = bare();
    let mut s = store();
    let price = |price, shop: &str| Change::Price { item: key.clone(), price, supplier: shop.into(), url: String::new() };
    let now = s.change(price(Some(4.0), "Shop")).unwrap();
    assert_eq!((item(&now, &key).item.price, item(&now, &key).sources.len()), (Some(4.0), 1));
    let now = s.change(price(None, "Shop")).unwrap();
    assert_eq!((item(&now, &key).item.price, item(&now, &key).item.supplier.as_str(), item(&now, &key).sources.len()), (None, "Shop", 1));
}

#[test]
fn a_wrong_source_is_refused() {
    let key = bare();
    let mut s = store();
    for (bad, why) in [
        (quote("", "", None, "USD"), "Give a shop"),
        (quote("Shop", "http://example.com", None, ""), "https://"),
        (quote("Shop", "", Some(-1.0), ""), "amount"),
        (quote("Shop", "", Some(f64::NAN), ""), "amount"),
        (quote("Shop", "", Some(1.0), "$"), "three letters"),
    ] {
        let e = s.change(add(&key, bad)).unwrap_err();
        assert!(e.contains(why), "{e}");
    }
    assert!(s.change(Change::Source { item: key.clone(), id: Some(0), quote: quote("Shop", "", None, ""), first: false }).is_err());
    assert!(s.change(add("station", quote("Shop", "", None, ""))).is_err(), "a made part isn't bought");
    assert!(item(&s.state().unwrap(), &key).sources.is_empty(), "nothing is left behind");
}

#[test]
fn the_history_tells_of_sources_and_going_back_keeps_them() {
    let key = bare();
    let mut s = store();
    let mut plan = project();
    plan.items.iter_mut().find(|i| i.key == key).unwrap().note = "New".into();
    s.load(&plan).unwrap();
    s.change(Change::Plan { take: true }).unwrap();
    let first = s.history().unwrap()[0].id;
    let now = s.change(add(&key, quote("Shop", SHOP, Some(2.5), "eur"))).unwrap();
    assert_eq!(s.history().unwrap()[0].what, format!("Added a source of {}: Shop, 2.50 EUR", item(&now, &key).item.name));
    let now = s.change(Change::Restore { before: first }).unwrap();
    assert_eq!((item(&now, &key).item.note.as_str(), item(&now, &key).sources.len()), (project().items.iter().find(|i| i.key == key).unwrap().note.as_str(), 1));
}

#[test]
fn another_pack_size_and_retiring_go_together_with_sources() {
    let key = listed();
    let mut s = store();
    s.change(add(&key, quote("Second", SHOP, Some(9.0), "USD"))).unwrap();
    let edit = |edits: serde_json::Value| serde_json::from_value::<Change>(serde_json::json!({ "do": "edit", "edits": edits })).unwrap();
    let pack = item(&s.state().unwrap(), &key).item.pack + 7.0;
    let now = s.change(edit(serde_json::json!([{ "do": "change_part", "part": key, "pack": pack }]))).unwrap();
    let sources = &item(&now, &key).sources;
    assert!(sources.len() == 2 && sources.iter().all(|s| s.price.is_none()), "no price is for this pack, in any currency");
    assert_eq!(sources[1].shop, "Second");

    let bare = bare();
    let before = now.no_source;
    let now = s.change(edit(serde_json::json!([{ "do": "retire_part", "part": bare }]))).unwrap();
    assert_eq!((item(&now, &bare).no_source, now.no_source), (false, before - 1), "nobody has to find a retired part");
}
