//! The menu bar on macOS. Elsewhere the page has the same keys: `KEYS` in src/commands.ts.

use crate::theme;
use tauri::menu::{AboutMetadata, HELP_SUBMENU_ID, Menu, MenuItem, PredefinedMenuItem as P, Submenu, WINDOW_SUBMENU_ID};
use tauri::{AppHandle, Wry};

pub fn create(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let name = app.package_info().name.clone();
    let about = AboutMetadata { name: Some(name.clone()), version: Some(app.package_info().version.to_string()), ..Default::default() };
    let item = |id: &str, text: &str, keys: Option<&str>| MenuItem::with_id(app, id, text, true, keys);
    let line = || P::separator(app);
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                name,
                true,
                &[
                    &P::about(app, None, Some(about))?,
                    &item("updates", "Check for Updates…", None)?,
                    &item("claude", "Claude Code…", None)?,
                    &line()?,
                    &P::services(app, None)?,
                    &line()?,
                    &P::hide(app, None)?,
                    &P::hide_others(app, None)?,
                    &line()?,
                    &P::quit(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "File",
                true,
                &[
                    &item("new-project", "New Project…", None)?,
                    &item("open-project", "Open Folder…", Some("CmdOrCtrl+O"))?,
                    &line()?,
                    &item("add-model", "Add Model File…", None)?,
                    &item("stepview", "Open in StepView", Some("Shift+CmdOrCtrl+O"))?,
                    &line()?,
                    &item("record", "Record Purchases…", Some("CmdOrCtrl+B"))?,
                    &item("export", "Save as Spreadsheet…", Some("Shift+CmdOrCtrl+E"))?,
                    &line()?,
                    &P::close_window(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Edit",
                true,
                &[
                    &P::undo(app, None)?,
                    &P::redo(app, None)?,
                    &line()?,
                    &P::cut(app, None)?,
                    &P::copy(app, None)?,
                    &P::paste(app, None)?,
                    &P::select_all(app, None)?,
                    &line()?,
                    &item("find", "Find…", Some("CmdOrCtrl+F"))?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "List",
                true,
                &[
                    &item("add-part", "Add Part…", Some("CmdOrCtrl+N"))?,
                    &item("change-part", "Change Part…", Some("CmdOrCtrl+E"))?,
                    &item("retire-part", "Retire Part…", None)?,
                    &line()?,
                    &item("add-order", "Add Works Order…", Some("Shift+CmdOrCtrl+N"))?,
                    &item("change-order", "Change Works Order…", None)?,
                    &item("order-parts", "Change Its Parts…", None)?,
                    &line()?,
                    &item("changes", "Changes Not Made Yet…", None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "View",
                true,
                &[
                    &item("next", "What's Next", Some("CmdOrCtrl+1"))?,
                    &item("orders", "Works Orders", Some("CmdOrCtrl+2"))?,
                    &item("buying", "Buying", Some("CmdOrCtrl+3"))?,
                    &item("bom", "Bill of Materials", Some("CmdOrCtrl+4"))?,
                    &item("designs", "Designs", Some("CmdOrCtrl+5"))?,
                    &item("commits", "Changes", Some("CmdOrCtrl+6"))?,
                    &line()?,
                    &item("back", "Back", Some("CmdOrCtrl+["))?,
                    &line()?,
                    &theme::menu::create(app)?,
                    &line()?,
                    &P::fullscreen(app, None)?,
                ],
            )?,
            &Submenu::with_id_and_items(app, WINDOW_SUBMENU_ID, "Window", true, &[&P::minimize(app, None)?, &P::maximize(app, None)?])?,
            &Submenu::with_id_and_items(app, HELP_SUBMENU_ID, "Help", true, &[&item("log", "Open Error Log", None)?])?,
        ],
    )
}
