//! What Claude is told of the phase that a design is in, and of the way that its part is made. Which files and checks
//! that takes isn't written in the guides: it comes from the domain, which refuses a revision by the same table.

use crate::project::{DesignView, Kind, Phase, RULES};

fn of_phase(phase: Phase) -> &'static str {
    match phase {
        Phase::Requirements => include_str!("guide/requirements.md"),
        Phase::Research => include_str!("guide/research.md"),
        Phase::Decisions => include_str!("guide/decisions.md"),
        Phase::Model => include_str!("guide/model.md"),
        Phase::Checks => include_str!("guide/checks.md"),
        Phase::Review => include_str!("guide/review.md"),
        Phase::Trial => include_str!("guide/trial.md"),
        Phase::Released => include_str!("guide/released.md"),
    }
}

/// None for the kinds that make nothing.
fn of_kind(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Print => Some(include_str!("guide/print.md")),
        Kind::Solder => Some(include_str!("guide/board.md")),
        Kind::Assemble => Some(include_str!("guide/assembly.md")),
        Kind::Decide | Kind::Design | Kind::Check => None,
    }
}

/// All of it as one text in Markdown. `rules`: the project's own, if it has any, or why they can't be read.
pub fn guide(d: &DesignView, rules: Result<Option<String>, String>) -> String {
    let mut all = vec![of_phase(d.phase).to_string()];
    // From then on it is up to the user, and nothing is drawn.
    if matches!(d.phase, Phase::Review | Phase::Trial | Phase::Released) {
        return all.concat();
    }
    let kinds: Vec<_> = d.kinds.iter().filter_map(|k| of_kind(*k)).collect();
    all.extend(kinds.iter().map(|k| k.to_string()));
    if kinds.is_empty() {
        all.push(include_str!("guide/unknown.md").into());
    }
    let list = |items: Vec<String>| items.iter().map(|i| format!("- {i}\n")).collect::<String>();
    let (own, left): (Vec<_>, Vec<_>) = d.tests().into_iter().partition(|t| t.is_run_by_jobview());
    let said = |all: Vec<crate::project::Test>| list(all.iter().map(|t| t.to_string()).collect());
    all.push(format!("# What a revision needs\n\n**Must:** JobView refuses one that lacks any of these files:\n\n{}", list(d.files().iter().map(|f| f.to_string()).collect())));
    all.push(format!("JobView tests these itself:\n\n{}", said(own)));
    if !left.is_empty() {
        all.push(format!("Test these yourself, and say how it went with `report_check`:\n\n{}", said(left)));
    }
    match rules {
        Ok(Some(rules)) if !rules.trim().is_empty() => all.push(format!(
            "# This project's own rules\n\nFrom `{RULES}` in the project's folder. Follow them too, and where they are stricter, they count. They can't switch off anything marked **Must** above.\n\n{}\n",
            rules.trim()
        )),
        Ok(_) => all.push(format!(
            "# This project's own rules\n\nIt has none. If the user says something that holds for every part, such as a wall thickness, a gap, colours or a font, propose to keep it in `{RULES}` in the project's folder, as plain Markdown. It then comes with this guide.\n"
        )),
        Err(e) => all.push(format!("# This project's own rules\n\nThey can't be read. Tell the user before you go on: {e}\n")),
    }
    all.join("\n")
}

#[cfg(test)]
mod tests;
