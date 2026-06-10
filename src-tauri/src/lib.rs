use tauri::Manager;

#[allow(dead_code)]
pub mod adb;
pub mod commands;
pub mod config;
pub mod error;
pub mod logging;
pub mod models;
pub mod notification;
pub mod process;
pub mod scrcpy;
pub mod state;
pub mod window_geometry;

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
            app.manage(state);

            // Kill all child processes when the main window is closed so that
            // scrcpy windows don't survive the dock.
            let handle = app.handle().clone();
            if let Some(window) = app.get_webview_window("main") {
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { .. } = event {
                        let state = handle.state::<state::AppState>();
                        state.process_manager.lock().close_all();
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::update_config,
            commands::get_runtime_status,
            commands::list_devices,
            commands::scan_apps,
            commands::refresh_app_metadata,
            commands::clear_app_metadata_cache,
            commands::launch_app,
            commands::list_running_windows,
            commands::refresh_window_geometry,
            commands::close_window,
            commands::close_all_windows,
            commands::save_layout,
            commands::delete_layout,
            commands::restore_layout,
            commands::list_sms_messages,
            commands::clear_sms_messages,
            commands::read_device_notifications,
            commands::get_recent_logs,
            commands::log_message,
            commands::get_battery_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
