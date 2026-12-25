//! The made-up project, for reading it as StepView and BoardView do: with this library alone.

// Not every test uses all of it.
#![allow(dead_code)]

use jobview_project::{Find, PartState, State, read};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A repository with the observatory in a folder, and files of its design. Gone at the end of a test.
pub struct Repository(pub PathBuf);

impl Drop for Repository {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Repository {
    pub fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let all = Self(std::env::temp_dir().join(format!("jobview-project-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))));
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/observatory");
        fs::create_dir_all(all.0.join(".git")).unwrap();
        for file in ["jobview.toml", "parts.toml"] {
            all.write(&format!("work/{file}"), &fs::read_to_string(from.join(file)).unwrap());
        }
        for order in fs::read_dir(from.join("orders")).unwrap().flatten() {
            all.write(&format!("work/orders/{}", order.file_name().to_string_lossy()), &fs::read_to_string(order.path()).unwrap());
        }
        for file in ["panel/print-1-face.3mf", "panel/print-2-knobs.3mf", "boards/README.md", "boards/sensor.csv", "desk/cut-list.csv"] {
            all.write(file, "");
        }
        for board in ["sensor", "usb", "main"] {
            all.write(&format!("boards/{board}.kicad_pcb"), "");
        }
        for file in ["boards/sensor.step", "boards/usb.step", "boards/main.step", "desk/frame.step", "desk/screen.step"] {
            all.write(file, "");
        }
        all.write("panel/panel.step", "#1=PRODUCT('face','face','',());\n#2=PRODUCT('knob 1','knob 1','',());\n#3=PRODUCT('circuit board','','',());\n");
        all
    }

    pub fn write(&self, name: &str, text: &str) {
        let file = self.0.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    pub fn change(&self, name: &str, from: &str, to: &str) {
        let text = fs::read_to_string(self.0.join(name)).unwrap().replace("\r\n", "\n");
        assert!(text.contains(from), "{name} has no {from}");
        self.write(name, &text.replacen(from, to, 1));
    }

    /// A board with these on it: reference, value, footprint and part number.
    pub fn board(&self, name: &str, on: &[[&str; 4]]) {
        let one = |[r, v, f, m]: &[&str; 4]| format!("(footprint \"{f}\" (property \"Reference\" \"{r}\") (property \"Value\" \"{v}\") (property \"MPN\" \"{m}\"))\n");
        self.write(&format!("boards/{name}.kicad_pcb"), &format!("(kicad_pcb (version 20260206)\n{})", on.iter().map(one).collect::<String>()));
    }

    pub fn state(&self) -> State {
        read(&self.0.join("work")).unwrap()
    }

    pub fn part_of(&self, file: &str, name: &str) -> Option<String> {
        self.state().part_of(&self.0.join(file), name).map(|i| i.part.key.clone())
    }

    pub fn progress(&self, part: &str) -> Option<PartState> {
        let state = self.state();
        state.progress(state.parts.iter().find(|i| i.part.key == part).unwrap())
    }
}
