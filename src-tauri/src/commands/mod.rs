use crate::adb::AdbAdapter;
use crate::config::{CachedAppConfig, DeviceConfig, LayoutConfig, LayoutItemConfig};
use crate::error::AppResult;
use crate::logging::append_log;
use crate::models::{
    AppEntry, DeviceInfo, LaunchRequest, RuntimeCheck, RuntimeStatus, RunningWindow,
    SmsMessage,
};
use crate::scrcpy::ScrcpyAdapter;
use crate::sms_bridge::SMS_BRIDGE_PORT;
use crate::state::AppState;
use tauri::State;
use uuid::Uuid;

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
    let mut apps = adb.scan_apps(&device_serial)?;

    let favorites = config
        .favorites
        .iter()
        .map(|favorite| favorite.stable_key())
        .collect::<std::collections::BTreeSet<_>>();
    let cached_apps = config
        .devices
        .get(&device_serial)
        .map(|device| device.apps.clone())
        .unwrap_or_default();

    for app in &mut apps {
        let cache_key = format!("{}/{}", app.package_name, app.activity_name);
        if let Some(cached) = cached_apps.get(&cache_key) {
            app.label = cached.label.clone();
            app.alias = cached.alias.clone();
            app.icon_cache_path = cached.icon_cache_path.clone();
        }
        app.favorite = favorites.contains(
            &crate::config::FavoriteAppKey {
                device_serial: app.device_serial.clone(),
                package_name: app.package_name.clone(),
                activity_name: app.activity_name.clone(),
            }
            .stable_key(),
        );
    }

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

#[tauri::command]
pub fn save_layout(
    name: String,
    windows: Vec<RunningWindow>,
    state: State<'_, AppState>,
) -> AppResult<LayoutConfig> {
    let layout = LayoutConfig {
        id: Uuid::new_v4().to_string(),
        name,
        items: windows
            .into_iter()
            .map(|window| LayoutItemConfig {
                device_serial: window.device_serial,
                package_name: window.package_name,
                activity_name: window.activity_name,
                title: window.title,
                profile: window.profile,
            })
            .collect(),
    };

    {
        let mut config = state.config.lock();
        config.layouts.push(layout.clone());
        state.config_store.save(&config)?;
    }

    append_log(
        &state.project_dir,
        &format!("saved layout id={} name={}", layout.id, layout.name),
    );
    Ok(layout)
}

#[tauri::command]
pub fn delete_layout(id: String, state: State<'_, AppState>) -> AppResult<()> {
    let mut config = state.config.lock();
    config.layouts.retain(|layout| layout.id != id);
    state.config_store.save(&config)?;
    append_log(&state.project_dir, &format!("deleted layout id={id}"));
    Ok(())
}

#[tauri::command]
pub fn restore_layout(
    id: String,
    devices: Vec<DeviceInfo>,
    state: State<'_, AppState>,
) -> AppResult<Vec<RunningWindow>> {
    let config = state.config.lock().clone();
    let Some(layout) = config.layouts.iter().find(|layout| layout.id == id) else {
        return Ok(Vec::new());
    };

    let adapter = ScrcpyAdapter::new(config.runtime.scrcpy_path);
    let mut restored = Vec::new();

    for item in &layout.items {
        let Some(device) = devices
            .iter()
            .find(|device| device.serial == item.device_serial && device.state == crate::models::DeviceState::Connected)
        else {
            continue;
        };

        let stderr_log_path = state
            .project_dir
            .join("logs")
            .join(format!("scrcpy-{}.log", item.device_serial.replace(['\\', '/', ':'], "_")));
        let window = state.process_manager.lock().launch(
            &adapter,
            LaunchRequest {
                device_serial: item.device_serial.clone(),
                package_name: item.package_name.clone(),
                activity_name: item.activity_name.clone(),
                title: item.title.clone(),
                profile: item.profile.clone(),
            },
            device.display_name.clone(),
            Some(stderr_log_path),
        )?;
        restored.push(window);
    }

    append_log(
        &state.project_dir,
        &format!("restored {} windows from layout id={id}", restored.len()),
    );
    Ok(restored)
}

#[tauri::command]
pub fn push_sms_message(
    device_serial: String,
    app_label: Option<String>,
    body: String,
    state: State<'_, AppState>,
) -> SmsMessage {
    let message = state
        .notification_store
        .lock()
        .push(device_serial, app_label, body);
    append_log(
        &state.project_dir,
        &format!(
            "received sms message id={} device={}",
            message.id, message.device_serial
        ),
    );
    message
}

#[tauri::command]
pub fn list_sms_messages(state: State<'_, AppState>) -> Vec<SmsMessage> {
    state.notification_store.lock().list()
}

#[tauri::command]
pub fn clear_sms_messages(state: State<'_, AppState>) {
    state.notification_store.lock().clear();
    append_log(&state.project_dir, "cleared sms messages");
}

#[tauri::command]
pub fn configure_sms_bridge(device_serial: String, state: State<'_, AppState>) -> AppResult<u16> {
    let config = state.config.lock().clone();
    let adb = AdbAdapter::new(config.runtime.adb_path);
    adb.reverse_tcp(&device_serial, SMS_BRIDGE_PORT)?;
    append_log(
        &state.project_dir,
        &format!("configured sms bridge for device={device_serial} port={SMS_BRIDGE_PORT}"),
    );
    Ok(SMS_BRIDGE_PORT)
}
