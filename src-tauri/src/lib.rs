mod phone;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(phone::Phone::default())
        .invoke_handler(tauri::generate_handler![
            phone::connect,
            phone::disconnect,
            phone::list_folder,
            phone::download,
            phone::cancel_download,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Conduit");
}
