mod menu;
mod offload;
mod phone;
mod settings;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // Replace Tauri's default menu so Settings… gets ⌘, (macOS).
        .menu(menu::build)
        .on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()))
        .manage(phone::Phone::default())
        .manage(settings::SettingsState::default())
        .manage(offload::OffloadState::default())
        .setup(|app| {
            let loaded = settings::load(app.handle());
            *app.state::<settings::SettingsState>().0.lock().unwrap() = loaded;
            let phone = app.state::<phone::Phone>().inner().clone();
            phone::watch(app.handle().clone(), phone);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            phone::connect,
            phone::disconnect,
            phone::refresh_storages,
            phone::list_folder,
            phone::download,
            phone::delete_objects,
            offload::plan_offload,
            offload::run_offload,
            offload::discard_offload,
            phone::cancel_download,
            settings::bootstrap,
            settings::update_settings,
            settings::settings_json,
            settings::apply_settings_json,
            settings::import_settings_json,
            settings::export_settings_json,
            settings::ensure_settings_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Conduit");
}
