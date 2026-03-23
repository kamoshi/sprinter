mod ai;
mod commands;
mod db;
mod markdown;
mod models;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    unsafe {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_models,
            commands::init_db,
            commands::status,
            commands::sprint_start,
            commands::sprint_wrap,
            commands::sprint_list,
            commands::goal_add,
            commands::goal_submit,
            commands::goal_give_up,
            commands::goal_list,
            commands::chat_history,
            commands::chat_message,
            commands::config_set_model,
            commands::config_set_strictness,
            commands::config_get,
            commands::journal_save,
            commands::journal_get,
            commands::journal_list
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
