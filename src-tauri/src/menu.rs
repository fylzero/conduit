//! The macOS menu bar, modelled on Lockshot's and Shipyard's. It replaces
//! Tauri's default menu so Conduit gets Settings… on ⌘, like a Mac app, and
//! so ⌘W closes the Settings or Change Log tab before the window: menu
//! shortcuts fire before the page sees the key.

use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Emitter, Manager, Runtime};

pub const OPEN_SETTINGS_ID: &str = "open-settings";
pub const CLOSE_TAB_OR_WINDOW_ID: &str = "close-tab-or-window";
pub const CHECK_FOR_UPDATES_ID: &str = "check-for-updates";
/*
 * Not the predefined Quit: that sends terminate: straight to NSApp, which
 * ends the process before Tauri can stop it. This one lets "Open
 * automatically when phone is connected" turn ⌘Q into closing the
 * window, so Conduit is still
 * there for the next phone.
 */
pub const QUIT_ID: &str = "app-quit";

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let pkg_info = app.package_info();
    let config = app.config();
    let about_metadata = AboutMetadata {
        name: Some(pkg_info.name.clone()),
        version: Some(pkg_info.version.to_string()),
        copyright: config.bundle.copyright.clone(),
        authors: config.bundle.publisher.clone().map(|p| vec![p]),
        ..Default::default()
    };

    let settings = MenuItem::with_id(
        app,
        OPEN_SETTINGS_ID,
        "Settings…",
        true,
        Some("CmdOrCtrl+,"),
    )?;
    let check_updates = MenuItem::with_id(
        app,
        CHECK_FOR_UPDATES_ID,
        "Check for Updates…",
        true,
        None::<&str>,
    )?;
    let close = MenuItem::with_id(
        app,
        CLOSE_TAB_OR_WINDOW_ID,
        "Close",
        true,
        Some("CmdOrCtrl+W"),
    )?;
    let quit = MenuItem::with_id(
        app,
        QUIT_ID,
        format!("Quit {}", pkg_info.name),
        true,
        Some("CmdOrCtrl+Q"),
    )?;

    let app_menu = Submenu::with_items(
        app,
        pkg_info.name.clone(),
        true,
        &[
            &PredefinedMenuItem::about(app, None, Some(about_metadata))?,
            &check_updates,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    // The App Store edition is updated by the App Store.
    if cfg!(feature = "app-store") {
        app_menu.remove(&check_updates)?;
    }

    Menu::with_items(
        app,
        &[
            &app_menu,
            &Submenu::with_items(app, "File", true, &[&close])?,
            &Submenu::with_items(
                app,
                "Edit",
                true,
                &[
                    &PredefinedMenuItem::undo(app, None)?,
                    &PredefinedMenuItem::redo(app, None)?,
                    &PredefinedMenuItem::separator(app)?,
                    &PredefinedMenuItem::cut(app, None)?,
                    &PredefinedMenuItem::copy(app, None)?,
                    &PredefinedMenuItem::paste(app, None)?,
                    &PredefinedMenuItem::select_all(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "View",
                true,
                &[&PredefinedMenuItem::fullscreen(app, None)?],
            )?,
            &Submenu::with_items(
                app,
                "Window",
                true,
                &[
                    &PredefinedMenuItem::minimize(app, None)?,
                    &PredefinedMenuItem::maximize(app, None)?,
                ],
            )?,
        ],
    )
}

pub fn handle_event(app: &AppHandle, id: &str) {
    if id == QUIT_ID {
        if crate::background::enabled(app) {
            crate::background::hide_main(app);
        } else {
            app.exit(0);
        }
        return;
    }
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    match id {
        OPEN_SETTINGS_ID => {
            crate::background::show_main(app);
            let _ = window.emit(OPEN_SETTINGS_ID, ());
        }
        CLOSE_TAB_OR_WINDOW_ID => {
            let _ = window.emit(CLOSE_TAB_OR_WINDOW_ID, ());
        }
        CHECK_FOR_UPDATES_ID => {
            crate::background::show_main(app);
            let _ = window.emit(CHECK_FOR_UPDATES_ID, ());
        }
        _ => {}
    }
}
