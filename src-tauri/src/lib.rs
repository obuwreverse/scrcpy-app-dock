use tauri::Manager;

pub mod adb;
pub mod commands;
pub mod config;
pub mod error;
pub mod logging;
pub mod models;
pub mod notification;
pub mod process;
pub mod scrcpy;
pub mod sms_bridge;
pub mod state;

#[cfg(test)]
mod tests;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let app_config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| ".".into()));
            let state = state::AppState::new(app_config_dir);
            sms_bridge::start_sms_bridge(state.notification_store.clone());
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::update_config,
            commands::get_runtime_status,
            commands::list_devices,
            commands::scan_apps,
            commands::launch_app,
            commands::list_running_windows,
            commands::close_window,
            commands::close_all_windows,
            commands::save_layout,
            commands::delete_layout,
            commands::restore_layout,
            commands::push_sms_message,
            commands::list_sms_messages,
            commands::clear_sms_messages,
            commands::configure_sms_bridge,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
