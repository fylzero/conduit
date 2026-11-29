mod adb;
mod background;
mod device;
mod menu;
mod offload;
mod phone;
mod settings;
mod wifi;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(background::autostart_plugin())
        // Replace Tauri's default menu so Settings… gets ⌘, (macOS).
        .menu(menu::build)
        .on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()))
        .manage(phone::Phone::default())
        .manage(settings::SettingsState::default())
        .manage(offload::OffloadState::default())
        .manage(wifi::Wifi::default())
        .setup(|app| {
            let loaded = settings::load(app.handle());
            *app.state::<settings::SettingsState>().0.lock().unwrap() = loaded.clone();
            if let Err(e) = background::apply(app.handle(), &loaded) {
                eprintln!("{e}");
            }
            wifi::apply(app.handle(), &loaded);
            // The window starts hidden (tauri.conf.json). Show it, unless the
            // login item started Conduit to wait in the menu bar.
            let at_login = std::env::args().any(|a| a == background::HIDDEN_ARG);
            if at_login && loaded.open_on_plug_in {
                background::hide_main(app.handle());
            } else {
                background::show_main(app.handle());
            }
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
            wifi::wifi_pair_qr,
            wifi::wifi_pair_code,
            wifi::wifi_pair_cancel,
            settings::bootstrap,
            settings::update_settings,
            settings::settings_json,
            settings::apply_settings_json,
            settings::import_settings_json,
            settings::export_settings_json,
            settings::ensure_settings_file,
            background::android_file_transfer_agent,
        ])
        .on_window_event(|window, event| {
            // With Open automatically when phone is connected on, closing the window
            // only hides it, so Conduit is still there for the next phone.
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    if background::enabled(window.app_handle()) {
                        api.prevent_close();
                        background::hide_main(window.app_handle());
                    }
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building Conduit")
        .run(|app, event| match event {
            // Clicking Conduit in the Dock or Finder while it waits in the
            // background brings the window back.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => background::show_main(app),
            _ => {
                let _ = app;
            }
        });
}
