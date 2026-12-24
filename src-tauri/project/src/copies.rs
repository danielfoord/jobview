//! Which copies in a project are of a file that the design has too, but with other contents.

use crate::files::{MODELS, version};
use std::collections::{HashMap, HashSet};
use std::fs::{File, read_dir};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

/// More than any design has. A project could also be in a folder with everything else that somebody has.
const MOST: usize = 50_000;

/// The copies, and the file of the design for each. `design` and `project` are folders.
pub fn outdated(copies: &[&Path], design: &Path, project: &Path) -> HashMap<PathBuf, PathBuf> {
    let wanted: HashSet<_> = copies.iter().filter_map(|c| c.file_name()).collect();
    if wanted.is_empty() {
        return HashMap::new();
    }
    let (mut found, mut folders, mut seen) = (Vec::new(), vec![design.to_path_buf()], 0);
    while let Some(folder) = folders.pop() {
        for e in read_dir(folder).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MOST {
                return HashMap::new();
            }
            let (path, name) = (e.path(), e.file_name());
            // This doesn't follow links, so it can't go round in circles or lead out of the design.
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_file() && wanted.contains(name.as_os_str()) {
                found.push(path);
            } else if kind.is_dir()
                && !name.to_string_lossy().starts_with('.')
                && name != "node_modules"
                && name != "target"
                && path != project.join(MODELS)
                && !path.join(".git").exists()
            {
                folders.push(path);
            }
        }
    }
    found.sort();
    let different = |copy: &&Path| {
        let mut named = found.iter().filter(|f| f.file_name() == copy.file_name()).peekable();
        let first = *named.peek()?;
        // With several of that name it may be any of them.
        (!named.any(|f| same(copy, f))).then(|| (copy.to_path_buf(), first.clone()))
    };
    copies.iter().filter_map(different).collect()
}

/// Whether two files have the same contents. They can be large, so they are read again only when one has changed.
fn same(a: &Path, b: &Path) -> bool {
    type Known = HashMap<(PathBuf, PathBuf), (String, bool)>;
    static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);
    let (Ok(x), Ok(y)) = (a.metadata(), b.metadata()) else { return false };
    if x.len() != y.len() {
        return false;
    }
    let (pair, versions) = ((a.to_path_buf(), b.to_path_buf()), format!("{} {}", version(&x), version(&y)));
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, same)) = known().get(&pair).filter(|(v, _)| *v == versions) {
        return *same;
    }
    let Ok(is) = compared(a, b) else { return false };
    known().insert(pair, (versions, is));
    is
}

fn compared(a: &Path, b: &Path) -> std::io::Result<bool> {
    let (mut a, mut b) = (BufReader::new(File::open(a)?), BufReader::new(File::open(b)?));
    let (mut x, mut y) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(true);
        }
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}
