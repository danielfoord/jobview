//! What JobView shares with StepView: reading model files, and showing them there.

use crate::project::ModelView;
use std::path::Path;
use stepview_loader::step::{Quality, pack};

type Res<T> = Result<T, String>;

fn path(model: &ModelView) -> Res<&str> {
    model.path.as_deref().ok_or_else(|| "That model file isn't there.".into())
}

/// Triangles, colours and names, packed as StepView does.
pub fn mesh(model: &ModelView) -> Res<Vec<u8>> {
    stepview_loader::load_model(Path::new(path(model)?), Quality::Normal, &|_| {}).map(|m| pack(&m))
}

/// `stepview://open?file=…&part=…`: StepView's src-tauri/src/link.rs
pub fn link(model: &ModelView) -> Res<String> {
    let mut url = tauri::Url::parse("stepview://open").map_err(|e| e.to_string())?;
    url.query_pairs_mut().append_pair("file", path(model)?).extend_pairs(model.parts.iter().map(|p| ("part", p)));
    Ok(url.into())
}

/// Opens the file in StepView with its parts selected. A StepView without links gets the file alone.
#[cfg(target_os = "macos")]
pub fn show(model: &ModelView) -> Res<()> {
    let open = |args: &[&str]| std::process::Command::new("open").args(args).output().is_ok_and(|o| o.status.success());
    if open(&[&link(model)?]) || open(&["-b", "dev.stepview.viewer", path(model)?]) { Ok(()) } else { Err("Can't open StepView. Is it installed?".into()) }
}

/// Opens the file in the app that the system has for it: StepView has links only on macOS.
#[cfg(not(target_os = "macos"))]
pub fn show(model: &ModelView) -> Res<()> {
    tauri_plugin_opener::open_path(path(model)?, None::<&str>).map_err(|e| format!("Can't open that file: {e}. Is StepView installed?"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_names_the_file_and_its_parts() {
        let model = ModelView { path: Some("/a b/x&y.step".into()), parts: vec!["wheel black".into(), "knob A/B".into()], ..Default::default() };
        let url = tauri::Url::parse(&link(&model).unwrap()).unwrap();
        assert_eq!((url.scheme(), url.host_str()), ("stepview", Some("open")));
        let query: Vec<_> = url.query_pairs().map(|(k, v)| format!("{k}={v}")).collect();
        assert_eq!(query, ["file=/a b/x&y.step", "part=wheel black", "part=knob A/B"]);
        assert!(link(&ModelView::default()).is_err());
    }
}
