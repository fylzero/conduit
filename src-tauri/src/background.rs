//! "Open automatically when phone is connected": with the setting on, Conduit starts
//! at login completely hidden (no window, no Dock or menu bar icon) and
//! shows its window when a phone appears, like Android File Transfer's
//! helper did. Closing the window or ⌘Q then hides it instead of quitting
//! (see menu.rs), so the next phone still opens it; opening Conduit again
//! (Spotlight, Launchpad, Finder) shows the window. Turning the setting off
//! makes ⌘Q quit again. Logging out or shutting down still quits.

use std::path::PathBuf;

#[cfg(not(feature = "app-store"))]
use tauri::Runtime;
use tauri::{AppHandle, Manager};
#[cfg(not(feature = "app-store"))]
use tauri_plugin_autostart::ManagerExt;

use crate::settings::{Settings, SettingsState};

/// Passed by the login item, so a start at login opens no window.
#[cfg_attr(feature = "app-store", allow(dead_code))]
pub const HIDDEN_ARG: &str = "--hidden";

#[cfg(not(feature = "app-store"))]
pub fn autostart_plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    let builder = tauri_plugin_autostart::Builder::new().args([HIDDEN_ARG]);
    // A Launch Agent needs no Automation permission, unlike AppleScript.
    #[cfg(target_os = "macos")]
    let builder = builder.macos_launcher(tauri_plugin_autostart::MacosLauncher::LaunchAgent);
    builder.build()
}

/// Whether the login item started this launch. The App Store edition's
/// login item can't pass arguments, so macOS's launch event says instead.
pub fn launched_at_login() -> bool {
    #[cfg(feature = "app-store")]
    return crate::sandbox::launched_as_login_item();
    #[cfg(not(feature = "app-store"))]
    std::env::args().any(|a| a == HIDDEN_ARG)
}

/// Whether the setting is on right now.
pub fn enabled(app: &AppHandle) -> bool {
    app.state::<SettingsState>()
        .0
        .lock()
        .map(|s| s.open_on_plug_in)
        .unwrap_or(false)
}

/// Bring the login item in line with `settings`. Called at launch and
/// whenever settings are saved.
pub fn apply(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let on = settings.open_on_plug_in;
    // Turned off while hidden: nothing would bring the window back.
    if !on {
        let hidden = app
            .get_webview_window("main")
            .and_then(|w| w.is_visible().ok())
            .is_some_and(|visible| !visible);
        if hidden {
            show_main(app);
        }
    }
    set_launch_at_login(app, on)
}

fn set_launch_at_login(app: &AppHandle, enabled: bool) -> Result<(), String> {
    // A dev build would register its binary under target/, which moves and
    // goes stale; leave the login item to installed builds.
    if cfg!(debug_assertions) {
        return Ok(());
    }
    #[cfg(feature = "app-store")]
    {
        let _ = app;
        crate::sandbox::set_login_item(enabled)
    }
    #[cfg(not(feature = "app-store"))]
    {
        set_launch_agent(app, enabled)
    }
}

#[cfg(not(feature = "app-store"))]
fn set_launch_agent(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    if launcher.is_enabled().unwrap_or(!enabled) == enabled {
        return Ok(());
    }
    let result = if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    };
    result.map_err(|e| {
        let verb = if enabled { "turn on" } else { "turn off" };
        format!("Could not {verb} opening at login: {e}")
    })
}

/// Show and focus the main window, with a Dock icon again.
pub fn show_main(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
        let _ = app.show();
        if cfg!(debug_assertions) {
            let _ = app.run_on_main_thread(restore_dock_icon);
        }
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Hide the main window and drop the Dock icon, so Conduit waits unseen.
pub fn hide_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    // An accessory app has no Dock icon and isn't in Command-Tab, but keeps
    // running, so the USB watcher still sees the next phone.
    #[cfg(target_os = "macos")]
    let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
}

/**
 * Put the app icon back on the Dock after switching from hidden to a
 * regular app. Bundled builds get it from the .app; an unbundled dev binary
 * only has the icon Tauri set at launch, which macOS drops while the app is
 * an accessory. Must run on the main thread. Same as Lockshot's.
 */
#[cfg(target_os = "macos")]
fn restore_dock_icon() {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};

    // The macOS squircle icon, the same one the bundled .app shows.
    let bytes: &[u8] = include_bytes!("../icons/icon.icns");
    // SAFETY: plain Foundation/AppKit calls on the main thread; every
    // object is checked for nil before use.
    unsafe {
        let data: *mut AnyObject = msg_send![
            class!(NSData),
            dataWithBytes: bytes.as_ptr() as *const std::ffi::c_void,
            length: bytes.len()
        ];
        if data.is_null() {
            return;
        }
        let image: *mut AnyObject = msg_send![class!(NSImage), alloc];
        let image: *mut AnyObject = msg_send![image, initWithData: data];
        if image.is_null() {
            return;
        }
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![app, setApplicationIconImage: image];
    }
}

/// Where Android File Transfer installs the helper that opens it on plug-in.
fn aft_agent_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(
        "Library/Application Support/Google/Android File Transfer/Android File Transfer Agent.app",
    ))
}

/// Whether Android File Transfer's helper is installed. It grabs the phone
/// on plug-in too, so Settings warns about it.
#[tauri::command]
pub fn android_file_transfer_agent() -> bool {
    aft_agent_path().is_some_and(|p| p.exists())
}
