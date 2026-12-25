//! The tests that JobView runs itself on the files of a revision. What is needed, and what follows, is in the domain.

mod rims;

use crate::process::finish;
use crate::project::{Found, Printer, Test, components_on};
use rims::Rims;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use stepview_loader::load_model;
use stepview_loader::step::graph::{BodyInstance, Node};
use stepview_loader::step::{Model, Quality, ShellMesh};

/// Runs those that this computer can. `files`: of the revision, by their paths in `design`.
pub fn run(tests: &[Test], design: &Path, files: &[String], printer: Option<&Printer>) -> Vec<(Test, Found)> {
    let all = |ending: &str| files.iter().filter(|f| ending_of(f) == ending).cloned().collect::<Vec<_>>();
    let steps = [all("step"), all("stp")].concat();
    let (prints, boards) = (all("3mf"), all("kicad_pcb"));
    // The schematics inside another one are tested with it: it is named after the project.
    let projects: HashSet<_> = all("kicad_pro").iter().map(|f| Path::new(f).with_extension("")).collect();
    let schematics: Vec<_> = all("kicad_sch").into_iter().filter(|f| projects.contains(&Path::new(f).with_extension(""))).collect();
    let wants = |any: &[Test]| tests.iter().any(|t| any.contains(t));
    let kicad = if wants(&[Test::Electrical, Test::DesignRules]) { kicad_cli() } else { None };
    let kicad = kicad.as_deref();

    std::thread::scope(|threads| {
        let shapes = threads.spawn(|| if wants(&[Test::Opens, Test::Closed, Test::Named]) { shapes(design, &steps) } else { vec![] });
        let fits = threads.spawn(|| printer.filter(|_| wants(&[Test::Fits])).and_then(|p| each(&prints, |f| fits(&load(&design.join(f))?, p))));
        let electrical = threads.spawn(|| kicad.filter(|_| wants(&[Test::Electrical])).and_then(|k| rules(k, "sch", design, &schematics)));
        let layout = threads.spawn(|| kicad.filter(|_| wants(&[Test::DesignRules])).and_then(|k| rules(k, "pcb", design, &boards)));
        let components = wants(&[Test::Components]).then(|| each(&boards, |f| known(&design.join(f)))).flatten();
        let mut found = shapes.join().unwrap_or_default();
        found.extend([(Test::Fits, fits), (Test::Electrical, electrical), (Test::DesignRules, layout)].into_iter().filter_map(|(t, f)| Some((t, f.join().ok()??))));
        found.extend(components.map(|c| (Test::Components, c)));
        found.retain(|(t, _)| tests.contains(t));
        found
    })
}

fn ending_of(file: &str) -> String {
    Path::new(file).extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()
}

/// The same test on several files: it passes if it does on each. None if there are none.
fn each(files: &[String], test: impl Fn(&str) -> Found) -> Option<Found> {
    joined(files.iter().map(|f| (f.as_str(), test(f))).collect())
}

fn joined(all: Vec<(&str, Found)>) -> Option<Found> {
    let several = all.len() > 1;
    let named = |f: &str, says: &str| if several { format!("{f}: {says}") } else { says.to_string() };
    let wrong: Vec<_> = all.iter().filter_map(|(f, x)| Some(named(f, x.as_ref().err()?))).collect();
    let right: Vec<_> = all.iter().filter_map(|(f, x)| Some(named(f, x.as_ref().ok()?))).collect();
    match () {
        () if all.is_empty() => None,
        () if wrong.is_empty() => Some(Ok(right.join("; "))),
        () => Some(Err(wrong.join("; "))),
    }
}

/// The first few of what is wrong, each once.
fn some(all: &[String]) -> String {
    let mut each: Vec<(&String, usize)> = Vec::new();
    for x in all {
        match each.iter_mut().find(|(y, _)| *y == x) {
            Some((_, n)) => *n += 1,
            None => each.push((x, 1)),
        }
    }
    let all: Vec<_> = each.into_iter().map(|(x, n)| if n > 1 { format!("{n} × {x}") } else { x.clone() }).collect();
    let shown = all.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
    if all.len() > 5 { format!("{shown} and {} more", all.len() - 5) } else { shown }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

// ------------------------------------------------------------------ shapes

fn load(file: &Path) -> Result<Model, String> {
    load_model(file, Quality::Normal, &|_| {})
}

fn shapes(design: &Path, files: &[String]) -> Vec<(Test, Found)> {
    let open = |file: &Path| Ok((load(file)?, Rims::read(&std::fs::read(file).map_err(|e| e.to_string())?)));
    let models: Vec<_> = files.iter().map(|f| (f.as_str(), open(&design.join(f)))).collect();
    let test = |test: Test, of: fn(&(Model, Rims)) -> Found| {
        let found = models.iter().map(|(f, m)| (*f, m.as_ref().map_err(|e: &String| format!("It doesn't open: {e}")).and_then(of))).collect();
        joined(found).map(|found| (test, found))
    };
    [test(Test::Opens, |(m, _)| opens(m)), test(Test::Closed, |(m, rims)| closed(m, rims)), test(Test::Named, |(m, _)| named(m))].into_iter().flatten().collect()
}

fn mesh<'a>(m: &'a Model, b: &BodyInstance) -> Option<&'a ShellMesh> {
    m.shells.iter().find(|(id, _)| *id == b.shell)?.1.as_ref()
}

/// Every shell, with the product that it is in. A solid with a cavity has two.
fn bodies(m: &Model) -> Vec<(&Node, &BodyInstance)> {
    fn all<'a>(n: &'a Node, into: &mut Vec<(&'a Node, &'a BodyInstance)>) {
        into.extend(n.bodies.iter().map(|b| (n, b)));
        n.children.iter().for_each(|c| all(c, into));
    }
    let mut found = Vec::new();
    all(&m.tree, &mut found);
    found
}

/// The names of those for which it holds, each once, or how many bodies there are.
fn none_that(m: &Model, wrong: impl Fn(&Node, &BodyInstance) -> bool, right: &str) -> Found {
    let all = bodies(m);
    let mut names: Vec<String> = all.iter().filter(|(n, b)| wrong(n, b)).map(|(_, b)| b.name.clone()).collect();
    names.dedup();
    let solids = all.iter().map(|(n, b)| (std::ptr::from_ref(*n), b.body)).collect::<HashSet<_>>().len();
    if names.is_empty() { Ok(format!("{}{right}", count(solids, "body", "bodies"))) } else { Err(some(&names)) }
}

fn opens(m: &Model) -> Found {
    none_that(m, |_, b| mesh(m, b).is_none_or(|s| s.failed_faces > 0), "").map_err(|e| format!("Some faces can't be read, of {e}"))
}

/// Either the file says that each edge joins two faces, or the shape has no gap.
fn closed(m: &Model, rims: &Rims) -> Found {
    let gaps = |b: &BodyInstance| mesh(m, b).is_none_or(|s| s.mass.open_edges + s.mass.flipped_edges > 0);
    none_that(m, |_, b| rims.of(b.shell) != Some(0) && gaps(b), ", all closed").map_err(|e| format!("Open: {e}"))
}

fn named(m: &Model) -> Found {
    let all = bodies(m);
    // With several products, the bodies of one share its name, such as a plate and what is inlaid in it. If everything is one
    // product, nothing tells them apart. The loader numbers bodies that have no name.
    let first = all.first().map(|(n, _)| std::ptr::from_ref(*n));
    let one = all.iter().all(|(n, _)| Some(std::ptr::from_ref(*n)) == first) && all.iter().any(|(_, b)| b.body != all[0].1.body);
    let nameless = |n: &Node, b: &BodyInstance| says_nothing(&b.name) || (one && b.name.contains(" · body ")) || (b.name.contains(" · body ") && says_nothing(&n.name));
    none_that(m, nameless, if all.len() == 1 { ", with a name" } else { ", each with a name" }).map_err(|e| format!("Without a name: {e}"))
}

/// What programs write if nobody gave a name, with or without a number after it.
fn says_nothing(name: &str) -> bool {
    let name = name.split(" · ").next().unwrap_or_default().to_lowercase();
    let word = name.trim_end_matches(|c: char| c.is_ascii_digit() || " ._-".contains(c));
    let usual = ["", "part", "body", "solid", "shell", "shape", "object", "compound", "component", "assembly", "product", "unnamed", "untitled", "none", "part__feature"];
    usual.contains(&word) || name.starts_with("open cascade step translator") || name.starts_with("=>")
}

// ------------------------------------------------------------------ the printer

/// Whether each thing in a print file fits, as it lies there or turned by a quarter. Where on the plate it goes is up to the
/// slicer.
fn fits(m: &Model, printer: &Printer) -> Found {
    let unit = match m.units.as_deref() {
        Some("µm") => 0.001,
        Some("cm") => 10.0,
        Some("m") => 1000.0,
        Some("in") => 25.4,
        Some("ft") => 304.8,
        _ => 1.0,
    };
    let alone = m.tree.bodies.iter().map(|b| (b.name.as_str(), size_of(m, &[b])));
    let together = m.tree.children.iter().map(|n| {
        let mut all = Vec::new();
        n.for_each_body(&mut |b| all.push(b.clone()));
        (n.name.as_str(), size_of(m, &all.iter().collect::<Vec<_>>()))
    });
    let things: Vec<_> = alone.chain(together).filter_map(|(name, size)| Some((name, size?.map(|s| s * unit)))).collect();
    let [w, d, h] = printer.size;
    let near = 0.01;
    let inside = |[x, y, z]: [f64; 3]| x.min(y) <= w.min(d) + near && x.max(y) <= w.max(d) + near && z <= h + near;
    let show = |(name, [x, y, z]): &(&str, [f64; 3])| format!("{name} is {x:.0} × {y:.0} × {z:.0} mm");
    let wrong: Vec<_> = things.iter().filter(|(_, size)| !inside(*size)).map(show).collect();
    if things.is_empty() {
        return Err("There is nothing in the print file".into());
    }
    if wrong.is_empty() { Ok(format!("{} for the {printer}", count(things.len(), "thing", "things"))) } else { Err(format!("Too large for the {printer}: {}", some(&wrong))) }
}

fn size_of(m: &Model, bodies: &[&BodyInstance]) -> Option<[f64; 3]> {
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for b in bodies {
        for p in mesh(m, b)?.positions.as_chunks::<3>().0 {
            let at = b.xform.apply(p.map(f64::from));
            for i in 0..3 {
                (low[i], high[i]) = (low[i].min(at[i]), high[i].max(at[i]));
            }
        }
    }
    (low[0] <= high[0]).then(|| [0, 1, 2].map(|i| high[i] - low[i]))
}

// ------------------------------------------------------------------ circuit boards

fn known(board: &Path) -> Found {
    let all = components_on(board).ok_or("The board can't be read")?;
    let without: Vec<_> = all.iter().filter(|c| c.mpn.is_empty() && matches!(c.value.as_str(), "" | "~")).map(|c| c.reference.clone()).collect();
    match () {
        () if all.is_empty() => Err("There is no component on the board".into()),
        () if without.is_empty() => Ok(count(all.len(), "component", "components")),
        () => Err(format!("Neither has {}", some(&without))),
    }
}

/// KiCad's program for the command line. None if KiCad isn't on this computer.
fn kicad_cli() -> Option<PathBuf> {
    let name = if cfg!(windows) { "kicad-cli.exe" } else { "kicad-cli" };
    let mut places: Vec<PathBuf> = std::env::var_os("PATH").iter().flat_map(std::env::split_paths).collect();
    places.extend(["/Applications/KiCad/KiCad.app/Contents/MacOS", "/usr/bin", "/usr/local/bin"].map(PathBuf::from));
    if cfg!(windows) {
        // One folder for each version.
        let mut versions: Vec<_> = std::fs::read_dir(r"C:\Program Files\KiCad").into_iter().flatten().flatten().map(|e| e.path().join("bin")).collect();
        versions.sort();
        places.extend(versions.into_iter().rev());
    }
    places.into_iter().map(|p| p.join(name)).find(|p| p.is_file())
}

/// KiCad's rules, `sch` or `pcb`, on each of these files. None if it can't be asked.
fn rules(kicad: &Path, what: &str, design: &Path, files: &[String]) -> Option<Found> {
    let all: Option<Vec<_>> = files.iter().map(|f| Some((f.as_str(), one_by_kicad(kicad, what, &design.join(f)).ok()?))).collect();
    joined(all?)
}

/// An error if KiCad didn't get to an answer.
fn one_by_kicad(kicad: &Path, what: &str, file: &Path) -> Result<Found, String> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let report = std::env::temp_dir().join(format!("jobview-kicad-{}-{}.json", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let mut command = Command::new(kicad);
    command.args([what, if what == "sch" { "erc" } else { "drc" }, "--format", "json", "--severity-all"]);
    if what == "pcb" {
        command.arg("--schematic-parity");
    }
    command.arg("--output").arg(&report).arg(file);
    // It leaves a file with how its window looks beside the project.
    let left = file.with_extension("kicad_prl");
    let was_there = left.exists();
    let ran = finish(command, Duration::from_secs(120));
    if !was_there {
        let _ = std::fs::remove_file(left);
    }
    let text = std::fs::read(&report);
    let _ = std::fs::remove_file(&report);
    let ran = ran?;
    match text.ok().and_then(|t| serde_json::from_slice(&t).ok()) {
        Some(report) if ran.status.success() => Ok(judged(&report)),
        _ => Ok(Err(format!("KiCad couldn't test it: {}", String::from_utf8_lossy(&ran.stderr).lines().last().unwrap_or("it doesn't say why").trim()))),
    }
}

/// Errors fail. Warnings are only told, and what the user excluded in KiCad isn't counted.
fn judged(report: &Value) -> Found {
    let list = |v: &Value, name: &str| v[name].as_array().cloned().unwrap_or_default();
    let mut all: Vec<Value> = ["violations", "unconnected_items", "schematic_parity"].iter().flat_map(|n| list(report, n)).collect();
    all.extend(list(report, "sheets").iter().flat_map(|s| list(s, "violations")));
    all.retain(|v| v["excluded"] != true);
    let of = |severity: &str| all.iter().filter(|v| v["severity"] == severity).map(|v| v["description"].as_str().unwrap_or("?").to_string()).collect::<Vec<_>>();
    let (errors, warnings) = (of("error"), of("warning"));
    let by = format!("KiCad {}", report["kicad_version"].as_str().unwrap_or_default());
    let mut told = if warnings.is_empty() { String::new() } else { format!(", {}: {}", count(warnings.len(), "warning", "warnings"), some(&warnings)) };
    if errors.is_empty() {
        return Ok(format!("{by}: no errors{told}"));
    }
    told = format!("{by}: {}: {}{told}", count(errors.len(), "error", "errors"), some(&errors));
    Err(told)
}

#[cfg(test)]
mod tests;
