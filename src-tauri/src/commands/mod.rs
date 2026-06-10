use crate::adb::{canonical_adb_device_identity, AdbAdapter};
use crate::config::{CachedAppConfig, DeviceConfig, LayoutConfig, LayoutItemConfig};
use crate::error::{AppError, AppResult};
use crate::logging::append_log;
use crate::models::{
    AppEntry, BatteryInfo, DeviceInfo, LaunchRequest, RunningWindow, RuntimeCheck, RuntimeStatus, SmsMessage,
};
use crate::scrcpy::ScrcpyAdapter;
use crate::state::AppState;
use tauri::State;
use uuid::Uuid;

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> crate::config::AppConfig {
    state.config.lock().clone()
}

#[tauri::command]
pub fn update_config(
    mut config: crate::config::AppConfig,
    state: State<'_, AppState>,
) -> AppResult<crate::config::AppConfig> {
    // Canonicalize favorite device_serial so favorites survive
    // connection-method switches (USB ↔ wireless ADB).
    for favorite in &mut config.favorites {
        favorite.device_serial = canonical_adb_device_identity(&favorite.device_serial);
    }
    state.config_store.save(&config)?;
    *state.config.lock() = config.clone();
    append_log(&state.project_dir, "config updated");
    Ok(config)
}

#[tauri::command]
pub async fn get_runtime_status(state: State<'_, AppState>) -> AppResult<RuntimeStatus> {
    let config = state.config.lock().clone();
    run_blocking(move || Ok(build_runtime_status(config))).await
}

fn build_runtime_status(config: crate::config::AppConfig) -> RuntimeStatus {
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
pub async fn list_devices(state: State<'_, AppState>) -> AppResult<Vec<DeviceInfo>> {
    let config = state.config.lock().clone();
    run_blocking(move || {
        let adb = AdbAdapter::new(config.runtime.adb_path.clone());
        adb.list_devices(config.default_device_serial.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn scan_apps(
    device_serial: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<AppEntry>> {
    append_log(&state.project_dir, &format!("扫描设备 {} 中的应用...", device_serial));
    let config = state.config.lock().clone();
    let scan_device_serial = device_serial.clone();
    let canonical_serial = canonical_adb_device_identity(&device_serial);
    let canonical_for_blocking = canonical_serial.clone();
    let apps = run_blocking(move || {
        let adb = AdbAdapter::new(config.runtime.adb_path.clone());
        let mut apps = adb.scan_apps(&scan_device_serial)?;
        let favorites = config
            .favorites
            .iter()
            .map(|favorite| favorite.stable_key())
            .collect::<std::collections::BTreeSet<_>>();
        let cached_apps = config
            .devices
            .get(&canonical_for_blocking)
            .map(|device| device.apps.clone())
            .unwrap_or_default();

        for app in &mut apps {
            app.canonical_serial = canonical_for_blocking.clone();
            let cache_key = format!("{}/{}", app.package_name, app.activity_name);
            if let Some(cached) = cached_apps.get(&cache_key) {
                app.label = cached.label.clone();
                app.alias = cached.alias.clone();
                if let Some(path) = &cached.icon_cache_path {
                    // Only restore if cached icon file still exists on disk
                    if std::path::Path::new(path).exists() {
                        app.icon_cache_path = Some(path.clone());
                    }
                }
                if let Some(profile) = &cached.last_launch_profile {
                    app.launch_defaults = profile.clone();
                }
            }
            app.favorite = favorites.contains(
                &crate::config::FavoriteAppKey {
                    device_serial: canonical_for_blocking.clone(),
                    package_name: app.package_name.clone(),
                    activity_name: app.activity_name.clone(),
                }
                .stable_key(),
            );
        }

        Ok(apps)
    })
    .await?;

    {
        let mut config = state.config.lock();
        let device_config = config
            .devices
            .entry(canonical_serial.clone())
            .or_insert_with(|| DeviceConfig {
                display_name: canonical_serial.clone(),
                apps: Default::default(),
                app_order: Default::default(),
            });

        for app in &apps {
            let key = format!("{}/{}", app.package_name, app.activity_name);
            let last_launch_profile = device_config
                .apps
                .get(&key)
                .and_then(|cached| cached.last_launch_profile.clone());
            device_config.apps.insert(
                key,
                CachedAppConfig {
                    label: app.label.clone(),
                    alias: app.alias.clone(),
                    package_name: app.package_name.clone(),
                    activity_name: app.activity_name.clone(),
                    favorite: app.favorite,
                    icon_cache_path: app.icon_cache_path.clone(),
                    last_launch_profile,
                },
            );
        }

        state.config_store.save(&config)?;
    }

    append_log(
        &state.project_dir,
        &format!("扫描完成: {} 个应用", apps.len()),
    );
    Ok(apps)
}

#[tauri::command]
pub async fn refresh_app_metadata(
    device_serial: String,
    app: AppEntry,
    state: State<'_, AppState>,
) -> AppResult<AppEntry> {
    let config = state.config.lock().clone();
    let project_dir = state.project_dir.clone();
    let refresh_device_serial = device_serial.clone();
    let refreshed = run_blocking(move || {
        let adb = AdbAdapter::new(config.runtime.adb_path.clone());
        Ok(adb.refresh_app_bridge(
            &refresh_device_serial,
            &app,
            &project_dir.join("app-metadata"),
        ))
    })
    .await?;

    {
        let mut config = state.config.lock();
        let canonical_serial = canonical_adb_device_identity(&device_serial);
        let device_config =
            config
                .devices
                .entry(canonical_serial)
                .or_insert_with(|| DeviceConfig {
                    display_name: device_serial.clone(),
                    apps: Default::default(),
                    app_order: Default::default(),
                });
        let key = format!("{}/{}", refreshed.package_name, refreshed.activity_name);
        let current = device_config.apps.get(&key);
        device_config.apps.insert(
            key,
            CachedAppConfig {
                label: refreshed.label.clone(),
                alias: current
                    .and_then(|cached| cached.alias.clone())
                    .or(refreshed.alias.clone()),
                package_name: refreshed.package_name.clone(),
                activity_name: refreshed.activity_name.clone(),
                favorite: refreshed.favorite,
                icon_cache_path: refreshed.icon_cache_path.clone(),
                last_launch_profile: current.and_then(|cached| cached.last_launch_profile.clone()),
            },
        );
        state.config_store.save(&config)?;
    }

    append_log(
        &state.project_dir,
        &format!(
            "refreshed metadata bridge device={} package={}",
            device_serial, refreshed.package_name
        ),
    );
    Ok(refreshed)
}

#[tauri::command]
pub fn launch_app(
    request: LaunchRequest,
    device_display_name: String,
    state: State<'_, AppState>,
) -> AppResult<RunningWindow> {
    let config = state.config.lock().clone();
    let adapter = ScrcpyAdapter::new(config.runtime.scrcpy_path);
    let args = adapter.build_args(&request);
    let cmdline = std::iter::once(adapter.path().to_string())
        .chain(args.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ");
    let title = request.title.clone();
    let stderr_log_path = state.project_dir.join("logs").join(format!(
        "scrcpy-{}.log",
        request.device_serial.replace(['\\', '/', ':'], "_")
    ));
    let window = state.process_manager.lock().launch_with_args(
        &adapter,
        &args,
        request,
        device_display_name,
        Some(stderr_log_path),
    )?;
    append_log(
        &state.project_dir,
        &format!(
            "启动: {} ({})", title, cmdline
        ),
    );
    Ok(window)
}

#[tauri::command]
pub fn list_running_windows(state: State<'_, AppState>) -> AppResult<Vec<RunningWindow>> {
    let windows = state.process_manager.lock().list();
    Ok(windows)
}

#[tauri::command]
pub fn refresh_window_geometry(state: State<'_, AppState>) -> AppResult<()> {
    state.process_manager.lock().refresh_geometry();
    Ok(())
}

#[tauri::command]
pub fn close_window(id: String, state: State<'_, AppState>) -> AppResult<()> {
    let closed = state.process_manager.lock().close(&id)?;
    if let Some(window) = closed {
        persist_window_profiles(&state, &[window])?;
    }
    append_log(&state.project_dir, &format!("closed window id={id}"));
    Ok(())
}

#[tauri::command]
pub fn close_all_windows(state: State<'_, AppState>) -> AppResult<()> {
    let closed = state.process_manager.lock().close_all();
    persist_window_profiles(&state, &closed)?;
    append_log(&state.project_dir, "closed all windows");
    Ok(())
}

fn persist_window_profiles(
    state: &State<'_, AppState>,
    windows: &[RunningWindow],
) -> AppResult<()> {
    if windows.is_empty() {
        return Ok(());
    }

    let mut changed = false;
    let mut config = state.config.lock();
    for window in windows {
        let device_config = config
            .devices
            .entry(canonical_adb_device_identity(&window.device_serial))
            .or_insert_with(|| DeviceConfig {
                display_name: window.device_display_name.clone(),
                apps: Default::default(),
                app_order: Default::default(),
            });
        let key = format!("{}/{}", window.package_name, window.activity_name);
        let app_config = device_config
            .apps
            .entry(key)
            .or_insert_with(|| CachedAppConfig {
                label: window.title.clone(),
                alias: None,
                package_name: window.package_name.clone(),
                activity_name: window.activity_name.clone(),
                favorite: false,
                icon_cache_path: None,
                last_launch_profile: None,
            });

        if app_config.last_launch_profile.as_ref() != Some(&window.profile) {
            app_config.last_launch_profile = Some(window.profile.clone());
            changed = true;
        }
    }

    if changed {
        state.config_store.save(&config)?;
    }

    Ok(())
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
        let Some(device) = devices.iter().find(|device| {
            device.serial == item.device_serial
                && device.state == crate::models::DeviceState::Connected
        }) else {
            continue;
        };

        let stderr_log_path = state.project_dir.join("logs").join(format!(
            "scrcpy-{}.log",
            item.device_serial.replace(['\\', '/', ':'], "_")
        ));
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
pub fn list_sms_messages(state: State<'_, AppState>) -> Vec<SmsMessage> {
    state
        .notification_store
        .lock()
        .list()
        .into_iter()
        .filter(|message| crate::notification::is_probable_sms_source(message.app_label.as_deref()))
        .collect()
}

#[tauri::command]
pub fn clear_sms_messages(state: State<'_, AppState>) {
    state.notification_store.lock().clear();
    append_log(&state.project_dir, "cleared sms messages");
}

#[tauri::command]
pub async fn read_device_notifications(
    device_serial: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<SmsMessage>> {
    let config = state.config.lock().clone();
    let notification_store = state.notification_store.clone();
    let project_dir = state.project_dir.clone();
    run_blocking(move || {
        let adb = AdbAdapter::new(config.runtime.adb_path.clone());
        let notifications = adb.read_notifications(&device_serial)?;
        let messages = notifications
            .into_iter()
            .filter(|notification| {
                crate::notification::is_probable_sms_source(notification.app_label.as_deref())
            })
            .filter_map(|notification| {
                notification_store.lock().push_if_new(
                    notification.device_serial,
                    notification.app_label,
                    notification.body,
                )
            })
            .collect::<Vec<_>>();
        append_log(
            &project_dir,
            &format!(
                "read {} adb notifications for device={device_serial}",
                messages.len()
            ),
        );
        Ok(messages)
    })
    .await
}

#[tauri::command]
pub async fn clear_app_metadata_cache(state: State<'_, AppState>) -> AppResult<()> {
    let project_dir = state.project_dir.clone();
    run_blocking(move || {
        let metadata_dir = project_dir.join("app-metadata");
        if metadata_dir.exists() {
            std::fs::remove_dir_all(&metadata_dir)?;
        }
        append_log(&project_dir, "cleared app metadata cache");
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn log_message(message: String, state: State<'_, AppState>) {
    append_log(&state.project_dir, &message);
}

#[tauri::command]
pub fn get_recent_logs(state: State<'_, AppState>) -> Vec<String> {
    crate::logging::read_recent_logs(&state.project_dir, 80)
}

#[tauri::command]
pub async fn get_battery_info(
    device_serial: String,
    state: State<'_, AppState>,
) -> AppResult<Option<BatteryInfo>> {
    let config = state.config.lock().clone();
    run_blocking(move || {
        let mut cmd = std::process::Command::new(&config.runtime.adb_path);
        #[cfg(windows)] { use std::os::windows::process::CommandExt; cmd.creation_flags(0x08000000); }
        let output = cmd
            .args(["-s", &device_serial, "shell", "dumpsys", "battery"])
            .output()?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let level = stdout.lines()
            .find(|l| l.trim().starts_with("level:"))
            .and_then(|l| l.split(':').nth(1))
            .and_then(|s| s.trim().parse::<u32>().ok());
        let charging = stdout.lines()
            .find(|l| l.trim().starts_with("status:"))
            .and_then(|l| l.split(':').nth(1))
            .map(|s| s.trim() != "3") // 3 = discharging
            .unwrap_or(false);
        Ok(level.map(|level| BatteryInfo { level, charging }))
    })
    .await
}

async fn run_blocking<T, F>(task: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> AppResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| AppError::Message(format!("background task failed: {error}")))?
}
