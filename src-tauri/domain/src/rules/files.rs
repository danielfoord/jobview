//! Files that the list names, and that aren't on this computer.

use super::{List, Problem};
use std::collections::HashSet;

/// A few are named one by one. If it is more, the project is probably not where its design is.
pub(super) fn missing_files(list: &List) -> Vec<Problem> {
    let todo = format!("Files of the design are looked for in {}. Bring them there, or take them off their parts and works orders.", list.disk.design);
    let new = |name: &str, of: &str| Problem { todo: todo.clone(), ..Problem::new(format!("The file {name} of {of} isn't there.")) };
    let mut gone: Vec<(&str, Problem)> = Vec::new();
    for i in list.items {
        gone.extend(i.models.iter().filter(|m| m.path.is_none()).map(|m| (m.name.as_str(), Problem { item: Some(i.item.key.clone()), ..new(&m.name, &i.item.name) })));
    }
    // A print file is named with the part that it makes.
    let known: HashSet<&str> = list.items.iter().flat_map(|i| &i.models).map(|m| m.name.as_str()).collect();
    for o in list.orders {
        let file = o.order.source.as_str();
        if !file.is_empty() && !known.contains(file) && !list.disk.order_files.contains_key(file) {
            gone.push((file, Problem { order: Some(o.order.key.clone()), ..new(file, &o.title()) }));
        }
    }
    if let [(first, _), .., (last, _)] = gone[..]
        && gone.len() > 5
    {
        return vec![Problem { todo, ..Problem::new(format!("{} files of the design aren't there, from {first} to {last}.", gone.len())) }];
    }
    gone.into_iter().map(|(_, p)| p).collect()
}
