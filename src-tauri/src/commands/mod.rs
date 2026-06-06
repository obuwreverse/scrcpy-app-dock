use crate::adb::AdbAdapter;
use crate::config::{CachedAppConfig, DeviceConfig};
use crate::error::AppResult;
use crate::logging::append_log;
use crate::models::{
    AppEntry, DeviceInfo, LaunchRequest, RuntimeCheck, RuntimeStatus, RunningWindow,
};
use crate::scrcpy::ScrcpyAdapter;
use crate::state::AppState;
use tauri::State;

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> crate::config::AppConfig {
    state.config.lock().clone()
}

#[tauri::command]
pub fn update_config(
    config: crate::config::AppConfig,
    state: State<'_, AppState>,
) -> AppResult<crate::config::AppConfig> {
    state.config_store.save(&config)?;
    *state.config.lock() = config.clone();
    append_log(&state.project_dir, "config updated");
    Ok(config)
}

#[tauri::command]
pub fn get_runtime_status(state: State<'_, AppState>) -> RuntimeStatus {
    let config = state.config.lock().clone();
    let adb = AdbAdapter::new(config.runtime.adb_path.clone());
    let scrcpy = ScrcpyAdapter::new(config.runtime.scrcpy_path.clone());

    RuntimeStatus {
        adb: match adb.check() {
            Ok(version) => RuntimeCheck {
                path: config.runtime.adb_path,
                available: true,
                version: Some(version),
                message: None,
            },
            Err(error) => RuntimeCheck {
                path: config.runtime.adb_path,
                available: false,
                version: None,
                message: Some(error.to_string()),
            },
        },
        scrcpy: match scrcpy.check_version() {
            Ok(version) => match scrcpy.supports_virtual_display() {
                Ok(true) => RuntimeCheck {
                    path: config.runtime.scrcpy_path,
                    available: true,
                    version: Some(version),
                    message: None,
                },
                Ok(false) => RuntimeCheck {
                    path: config.runtime.scrcpy_path,
                    available: false,
                    version: Some(version),
                    message: Some("scrcpy does not advertise virtual display support".to_string()),
                },
                Err(error) => RuntimeCheck {
                    path: config.runtime.scrcpy_path,
                    available: false,
                    version: Some(version),
                    message: Some(error.to_string()),
                },
            },
            Err(error) => RuntimeCheck {
                path: config.runtime.scrcpy_path,
                available: false,
                version: None,
                message: Some(error.to_string()),
            },
        },
    }
}

#[tauri::command]
pub fn list_devices(state: State<'_, AppState>) -> AppResult<Vec<DeviceInfo>> {
    let config = state.config.lock().clone();
    let adb = AdbAdapter::new(config.runtime.adb_path);
    adb.list_devices(config.default_device_serial.as_deref())
}

#[tauri::command]
pub fn scan_apps(device_serial: String, state: State<'_, AppState>) -> AppResult<Vec<AppEntry>> {
    let config = state.config.lock().clone();
    let adb = AdbAdapter::new(config.runtime.adb_path);
    let apps = adb.scan_apps(&device_serial)?;

    {
        let mut config = state.config.lock();
        let device_config = config
            .devices
            .entry(device_serial.clone())
            .or_insert_with(|| DeviceConfig {
                display_name: device_serial.clone(),
                apps: Default::default(),
            });

        for app in &apps {
            device_config.apps.insert(
                format!("{}/{}", app.package_name, app.activity_name),
                CachedAppConfig {
                    label: app.label.clone(),
                    alias: app.alias.clone(),
                    package_name: app.package_name.clone(),
                    activity_name: app.activity_name.clone(),
                    favorite: app.favorite,
                    icon_cache_path: app.icon_cache_path.clone(),
                },
            );
        }

        state.config_store.save(&config)?;
    }

    append_log(
        &state.project_dir,
        &format!("scanned {} apps for device={device_serial}", apps.len()),
    );
    Ok(apps)
}

#[tauri::command]
pub fn launch_app(
    request: LaunchRequest,
    device_display_name: String,
    state: State<'_, AppState>,
) -> AppResult<RunningWindow> {
    let config = state.config.lock().clone();
    let adapter = ScrcpyAdapter::new(config.runtime.scrcpy_path);
    let stderr_log_path = state
        .project_dir
        .join("logs")
        .join(format!("scrcpy-{}.log", request.device_serial.replace(['\\', '/', ':'], "_")));
    let window = state
        .process_manager
        .lock()
        .launch(&adapter, request, device_display_name, Some(stderr_log_path))?;
    append_log(
        &state.project_dir,
        &format!(
            "launched window id={} device={} package={} pid={}",
            window.id, window.device_serial, window.package_name, window.pid
        ),
    );
    Ok(window)
}

#[tauri::command]
pub fn list_running_windows(state: State<'_, AppState>) -> Vec<RunningWindow> {
    state.process_manager.lock().list()
}

#[tauri::command]
pub fn close_window(id: String, state: State<'_, AppState>) -> AppResult<()> {
    state.process_manager.lock().close(&id)?;
    append_log(&state.project_dir, &format!("closed window id={id}"));
    Ok(())
}

#[tauri::command]
pub fn close_all_windows(state: State<'_, AppState>) {
    state.process_manager.lock().close_all();
    append_log(&state.project_dir, "closed all windows");
}
