//! Settings, kept as pretty JSON in the app data folder, with the commands
//! the Settings page uses: plain edits, the JSON editor, import and export.
//! Same shape as Lockshot, Recon and Shipyard.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

const SETTINGS_FILE: &str = "settings.json";
/// Biggest file Import will read; real settings are well under 1 KB.
const IMPORT_LIMIT: u64 = 1024 * 1024;
pub const THEMES: [&str; 3] = ["system", "light", "dark"];
/// The nine spots a toast can show in; the same ids as src/toastPosition.ts.
pub const TOAST_POSITIONS: [&str; 9] = [
    "top-left",
    "top-center",
    "top-right",
    "middle-left",
    "middle-center",
    "middle-right",
    "bottom-left",
    "bottom-center",
    "bottom-right",
];
/// Width of the file browser's sidebar in pixels, as dragged by its edge.
pub const SIDEBAR_WIDTH: std::ops::RangeInclusive<u32> = 160..=360;
pub const DEFAULT_SIDEBAR_WIDTH: u32 = 208;

/// A folder on the phone whose files Offload moves to the Mac.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OffloadFolder {
    /// The storage's name as the phone reports it, like "Internal storage".
    pub storage: String,
    /// Path from that storage's top, like "DCIM/Camera".
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Settings {
    /// "system", "light" or "dark".
    pub theme: String,
    /// Where toasts show in the window: "top-left", "middle-center",
    /// "bottom-right" and so on, nine in all.
    pub toast_position: String,
    /// Where downloads go; empty for the Downloads folder.
    pub download_dir: String,
    /// Show files and folders whose names start with a dot.
    pub show_hidden_files: bool,
    /// Width of the file browser's sidebar in pixels.
    pub sidebar_width: u32,
    /// Folders Offload empties into the download folder.
    pub offload_folders: Vec<OffloadFolder>,
    /// Start at login and open automatically when phone is connected.
    pub open_on_plug_in: bool,
    /// Also find paired phones on the WiFi network (wireless debugging).
    pub connect_over_wifi: bool,
    /// Look for a new version at launch and every few hours.
    pub auto_check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            toast_position: "bottom-left".into(),
            download_dir: String::new(),
            show_hidden_files: false,
            sidebar_width: DEFAULT_SIDEBAR_WIDTH,
            offload_folders: Vec::new(),
            open_on_plug_in: false,
            connect_over_wifi: false,
            auto_check_updates: true,
        }
    }
}

#[derive(Default)]
pub struct SettingsState(pub Mutex<Settings>);

/// What the page needs at start-up.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    settings: Settings,
    settings_path: String,
    default_download_dir: String,
}

pub fn path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|err| format!("Could not find the app data folder: {err}"))?;
    fs::create_dir_all(&dir)
        .map_err(|err| format!("Could not create the app data folder: {err}"))?;
    Ok(dir.join(SETTINGS_FILE))
}

/// Read the settings file, falling back to defaults if it is missing or bad.
pub fn load(app: &AppHandle) -> Settings {
    path(app)
        .ok()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| from_json(&raw).ok())
        .unwrap_or_default()
}

fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    fs::write(path(app)?, to_json(settings)?)
        .map_err(|err| format!("Could not write {SETTINGS_FILE}: {err}"))
}

pub fn to_json(settings: &Settings) -> Result<String, String> {
    serde_json::to_string_pretty(settings)
        .map(|raw| raw + "\n")
        .map_err(|err| format!("Could not write the settings as JSON: {err}"))
}

/// Parse settings typed or imported by the user, saying exactly what is
/// wrong: bad JSON with its line and column, an unknown key, or a bad value.
/// Missing keys keep their defaults.
pub fn from_json(raw: &str) -> Result<Settings, String> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|err| {
        format!(
            "Line {}, column {}: {}",
            err.line(),
            err.column(),
            json_error_text(&err)
        )
    })?;
    if !value.is_object() {
        return Err("Settings must be a JSON object, like { \"theme\": \"dark\" }.".into());
    }
    let settings: Settings = serde_json::from_value(value).map_err(|err| {
        let text = capitalize(&err.to_string());
        // serde names the field with backticks; match the rest of the app.
        let text = text.replace('`', "\"");
        match text.strip_prefix("Unknown field ") {
            Some(rest) => format!(
                "{} is not a Conduit setting.",
                rest.split(',').next().unwrap_or(rest).trim()
            ),
            None => format!("{text}."),
        }
    })?;
    validate(&settings)?;
    Ok(settings)
}

fn validate(settings: &Settings) -> Result<(), String> {
    if !THEMES.contains(&settings.theme.as_str()) {
        return Err(format!("\"theme\" must be one of {}.", THEMES.join(", ")));
    }
    if !TOAST_POSITIONS.contains(&settings.toast_position.as_str()) {
        return Err(format!(
            "\"toastPosition\" must be one of {}.",
            TOAST_POSITIONS.join(", ")
        ));
    }
    for (i, folder) in settings.offload_folders.iter().enumerate() {
        let parts: Vec<&str> = folder.path.split('/').collect();
        if folder.storage.trim().is_empty() {
            return Err(format!(
                "\"offloadFolders\"[{i}] needs a \"storage\", like \"Internal storage\"."
            ));
        }
        if folder.path.is_empty()
            || parts
                .iter()
                .any(|p| p.is_empty() || *p == "." || *p == "..")
        {
            return Err(format!(
                "\"offloadFolders\"[{i}].path must be a folder path like \"DCIM/Camera\", without leading or trailing slashes."
            ));
        }
        if settings.offload_folders[..i].contains(folder) {
            return Err(format!("\"offloadFolders\" lists {} twice.", folder.path));
        }
    }
    if !SIDEBAR_WIDTH.contains(&settings.sidebar_width) {
        return Err(format!(
            "\"sidebarWidth\" must be between {} and {}.",
            SIDEBAR_WIDTH.start(),
            SIDEBAR_WIDTH.end()
        ));
    }
    Ok(())
}

/// serde_json's message without the " at line X column Y" it appends.
fn json_error_text(err: &serde_json::Error) -> String {
    let text = err.to_string();
    capitalize(
        text.rsplit_once(" at line ")
            .map_or(text.as_str(), |(head, _)| head),
    )
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

/// The Downloads folder. In the App Sandbox the home folder is the app's
/// container, whose Downloads is a link to the real one; follow it so the
/// real path is used and shown.
fn default_download_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    Ok(fs::canonicalize(&dir).unwrap_or(dir))
}

/// The folder downloads go to.
pub fn download_dir(app: &AppHandle, settings: &Settings) -> Result<PathBuf, String> {
    if settings.download_dir.is_empty() {
        default_download_dir(app)
    } else {
        Ok(PathBuf::from(&settings.download_dir))
    }
}

#[tauri::command]
pub fn bootstrap(app: AppHandle, state: State<SettingsState>) -> Result<Bootstrap, String> {
    Ok(Bootstrap {
        settings: state.0.lock().unwrap().clone(),
        settings_path: path(&app)?.display().to_string(),
        default_download_dir: default_download_dir(&app)
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
    })
}

/// Save settings changed on the Settings page.
#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<SettingsState>,
    settings: Settings,
) -> Result<Settings, String> {
    validate(&settings)?;
    save(&app, &settings)?;
    // The open panel's access to a newly picked folder ends when Conduit
    // quits; a bookmark keeps it (App Store edition only).
    #[cfg(feature = "app-store")]
    crate::sandbox::remember_folder(&app, &settings.download_dir);
    *state.0.lock().unwrap() = settings.clone();
    crate::background::apply(&app, &settings)?;
    crate::wifi::apply(&app, &settings);
    Ok(settings)
}

/// The saved settings as the JSON page shows them.
#[tauri::command]
pub fn settings_json(state: State<SettingsState>) -> Result<String, String> {
    to_json(&state.0.lock().unwrap())
}

/// Replace every setting with JSON from the editor. Nothing changes unless
/// all of it is valid.
#[tauri::command]
pub fn apply_settings_json(
    app: AppHandle,
    state: State<SettingsState>,
    raw: String,
) -> Result<Settings, String> {
    let next = from_json(&raw)?;
    save(&app, &next)?;
    *state.0.lock().unwrap() = next.clone();
    crate::background::apply(&app, &next)?;
    crate::wifi::apply(&app, &next);
    Ok(next)
}

/// Read a settings file into the editor. It is checked but not applied until
/// the user saves.
#[tauri::command]
pub fn import_settings_json(path: String) -> Result<String, String> {
    let size = fs::metadata(&path)
        .map_err(|err| format!("Could not read {path}: {err}"))?
        .len();
    if size > IMPORT_LIMIT {
        return Err("That file is too big to be Conduit settings.".into());
    }
    let raw = fs::read_to_string(&path).map_err(|err| format!("Could not read {path}: {err}"))?;
    to_json(&from_json(&raw)?)
}

/// Write the saved settings to a file of the user's choosing.
#[tauri::command]
pub fn export_settings_json(state: State<SettingsState>, path: String) -> Result<(), String> {
    let raw = to_json(&state.0.lock().unwrap())?;
    fs::write(&path, raw).map_err(|err| format!("Could not write {path}: {err}"))
}

/// Make sure the settings file exists, so it can be shown in Finder.
#[tauri::command]
pub fn ensure_settings_file(app: AppHandle, state: State<SettingsState>) -> Result<String, String> {
    let p = path(&app)?;
    if !p.exists() {
        save(&app, &state.0.lock().unwrap())?;
    }
    Ok(p.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_the_defaults() {
        let raw = to_json(&Settings::default()).unwrap();
        assert_eq!(from_json(&raw).unwrap(), Settings::default());
    }

    #[test]
    fn missing_keys_keep_their_defaults() {
        let s = from_json(r#"{ "theme": "dark" }"#).unwrap();
        assert_eq!(s.theme, "dark");
        assert_eq!(s.toast_position, "bottom-left");
        assert!(!s.show_hidden_files);
        assert_eq!(s.download_dir, "");
        assert_eq!(s.sidebar_width, DEFAULT_SIDEBAR_WIDTH);
        assert!(s.offload_folders.is_empty());
    }

    #[test]
    fn reports_where_the_json_breaks() {
        let err = from_json("{\n  \"theme\": \"dark\",\n}").unwrap_err();
        assert!(err.starts_with("Line 3, column 1: "), "{err}");
        assert!(!err.contains(" at line "), "{err}");
    }

    #[test]
    fn checks_offload_folders() {
        let ok = from_json(
            r#"{ "offloadFolders": [{ "storage": "Internal storage", "path": "DCIM/Camera" }] }"#,
        )
        .unwrap();
        assert_eq!(ok.offload_folders[0].path, "DCIM/Camera");
        for bad in [
            r#"{ "offloadFolders": [{ "storage": "Internal storage", "path": "/DCIM" }] }"#,
            r#"{ "offloadFolders": [{ "storage": "Internal storage", "path": "DCIM/../x" }] }"#,
            r#"{ "offloadFolders": [{ "storage": "", "path": "DCIM" }] }"#,
            r#"{ "offloadFolders": [{ "storage": "a", "path": "DCIM" }, { "storage": "a", "path": "DCIM" }] }"#,
            r#"{ "offloadFolders": [{ "storage": "a", "path": "DCIM", "extra": 1 }] }"#,
        ] {
            assert!(from_json(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_unknown_keys() {
        let err = from_json(r#"{ "colour": "red" }"#).unwrap_err();
        assert_eq!(err, "\"colour\" is not a Conduit setting.");
    }

    #[test]
    fn rejects_bad_values() {
        assert!(from_json(r#"{ "theme": "blue" }"#)
            .unwrap_err()
            .contains("\"theme\""));
        assert!(from_json(r#"{ "showHiddenFiles": "yes" }"#).is_err());
        assert!(from_json(r#"{ "toastPosition": "middle" }"#)
            .unwrap_err()
            .contains("\"toastPosition\""));
        assert!(from_json("[]").unwrap_err().contains("JSON object"));
        assert!(from_json(r#"{ "sidebarWidth": 40 }"#)
            .unwrap_err()
            .contains("\"sidebarWidth\""));
    }
}
