pub mod adb;
pub mod commands;
pub mod config;
pub mod error;
pub mod logging;
pub mod models;
pub mod process;
pub mod scrcpy;
pub mod state;

#[cfg(test)]
mod tests;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let project_dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));

    tauri::Builder::default()
        .manage(state::AppState::new(project_dir))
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
