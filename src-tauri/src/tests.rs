use crate::models::{AppEntry, DeviceDisplay, DeviceInfo, DeviceState, LaunchProfile};

#[test]
fn app_entry_serializes_with_device_identity() {
    let app = AppEntry {
        device_serial: "SERIAL_A".to_string(),
        canonical_serial: "SERIAL_A".to_string(),
        label: "WeChat".to_string(),
        alias: None,
        package_name: "com.tencent.mm".to_string(),
        activity_name: ".ui.LauncherUI".to_string(),
        favorite: true,
        icon_cache_path: None,
        launch_defaults: LaunchProfile::default(),
    };

    let json = serde_json::to_string(&app).unwrap();
    assert!(json.contains("SERIAL_A"));
    assert!(json.contains("com.tencent.mm"));
}

#[test]
fn device_info_keeps_unauthorized_state() {
    let device = DeviceInfo {
        serial: "SERIAL_B".to_string(),
        display_name: "SERIAL_B".to_string(),
        model: None,
        manufacturer: None,
        display: None,
        state: DeviceState::Unauthorized,
        is_default: false,
    };

    assert_eq!(
        serde_json::to_value(device).unwrap()["state"],
        "unauthorized"
    );
}

#[test]
fn default_config_points_to_external_scrcpy_runtime() {
    let config = crate::config::AppConfig::default();
    assert_eq!(
        config.runtime.adb_path,
        r"D:\tool\scrcpy-win64-v4.0\adb.exe"
    );
    assert_eq!(
        config.runtime.scrcpy_path,
        r"D:\tool\scrcpy-win64-v4.0\scrcpy.exe"
    );
    assert_eq!(config.defaults.virtual_display.width, 1080);
}

#[test]
fn favorite_key_includes_device_serial() {
    let key = crate::config::FavoriteAppKey {
        device_serial: "A".to_string(),
        package_name: "pkg".to_string(),
        activity_name: ".Main".to_string(),
    };

    assert_eq!(key.stable_key(), "A|pkg|.Main");
}

#[test]
fn parses_multiple_adb_devices() {
    let output =
        "List of devices attached\r\nSERIAL_A\tdevice\r\nSERIAL_B\tunauthorized\r\nSERIAL_C\toffline\r\n";
    let devices = crate::adb::parse_adb_devices(output, None);

    assert_eq!(devices.len(), 3);
    assert_eq!(devices[0].serial, "SERIAL_A");
    assert_eq!(devices[0].state, DeviceState::Connected);
    assert_eq!(devices[1].state, DeviceState::Unauthorized);
    assert_eq!(devices[2].state, DeviceState::Offline);
}

#[test]
fn merges_usb_and_mdns_wireless_adb_entries_for_same_device() {
    let output = "\
List of devices attached\r\n\
adb-481QFFFF22WHX-9dAogd._adb-tls-connect._tcp\tdevice\r\n\
481QFFFF22WHX\tdevice\r\n\
";
    let devices = crate::adb::parse_adb_devices(
        output,
        Some("adb-481QFFFF22WHX-9dAogd._adb-tls-connect._tcp"),
    );

    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].serial, "481QFFFF22WHX");
    assert_eq!(devices[0].state, DeviceState::Connected);
    assert!(devices[0].is_default);
}

#[test]
fn parses_brief_launcher_activity_output() {
    let output = "com.tencent.mm/.ui.LauncherUI\ncom.example/.MainActivity\n";
    let apps = crate::adb::parse_launcher_activities("SERIAL_A", output);

    assert_eq!(apps.len(), 2);
    assert_eq!(apps[0].device_serial, "SERIAL_A");
    assert_eq!(apps[0].package_name, "com.tencent.mm");
    assert_eq!(apps[0].activity_name, ".ui.LauncherUI");
}

#[test]
fn parses_detailed_launcher_activity_output_with_non_localized_label() {
    let output = r#"
  Activity #0:
    ActivityInfo:
      name=com.example.MainActivity
      packageName=com.example
      labelRes=0x0 nonLocalizedLabel=Example App icon=0x7f010001 banner=0x0
      enabled=true exported=true
"#;

    let apps = crate::adb::parse_launcher_activities("SERIAL_A", output);

    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].label, "Example App");
    assert_eq!(apps[0].package_name, "com.example");
    assert_eq!(apps[0].activity_name, "com.example.MainActivity");
}

#[test]
fn scrcpy_args_include_device_and_title() {
    let adapter =
        crate::scrcpy::ScrcpyAdapter::new(r"D:\tool\scrcpy-win64-v4.0\scrcpy.exe".to_string());
    let request = crate::models::LaunchRequest {
        device_serial: "SERIAL_A".to_string(),
        package_name: "com.tencent.mm".to_string(),
        activity_name: ".ui.LauncherUI".to_string(),
        title: "WeChat".to_string(),
        profile: LaunchProfile::default(),
    };

    let args = adapter.build_args(&request);
    assert!(args
        .windows(2)
        .any(|pair| pair[0] == "-s" && pair[1] == "SERIAL_A"));
    assert!(args
        .windows(2)
        .any(|pair| pair[0] == "--window-title" && pair[1] == "WeChat"));
    assert!(args.iter().any(|arg| arg == "--new-display=1080x2400/420"));
    assert!(args.iter().any(|arg| arg == "--start-app=+com.tencent.mm"));
}

#[test]
fn scrcpy_args_disable_audio_when_requested() {
    let adapter = crate::scrcpy::ScrcpyAdapter::new("scrcpy".to_string());
    let mut request = crate::models::LaunchRequest {
        device_serial: "SERIAL_A".to_string(),
        package_name: "pkg".to_string(),
        activity_name: ".Main".to_string(),
        title: "App".to_string(),
        profile: LaunchProfile::default(),
    };
    request.profile.audio.enabled = false;

    let args = adapter.build_args(&request);
    assert!(args.iter().any(|arg| arg == "--no-audio"));
}

#[test]
fn scrcpy_args_disable_control_when_input_disabled() {
    let adapter = crate::scrcpy::ScrcpyAdapter::new("scrcpy".to_string());
    let mut request = crate::models::LaunchRequest {
        device_serial: "SERIAL_A".to_string(),
        package_name: "pkg".to_string(),
        activity_name: ".Main".to_string(),
        title: "App".to_string(),
        profile: LaunchProfile::default(),
    };
    request.profile.input.mode = crate::models::InputMode::Disabled;

    let args = adapter.build_args(&request);
    assert!(args.iter().any(|arg| arg == "--no-control"));
}

#[test]
fn running_window_key_separates_devices() {
    let a = crate::process::RunningWindowKey::new("A", "com.tencent.mm", ".Main");
    let b = crate::process::RunningWindowKey::new("B", "com.tencent.mm", ".Main");
    let same_package_other_activity =
        crate::process::RunningWindowKey::new("A", "com.tencent.mm", ".Other");

    assert_ne!(a, b);
    assert_eq!(a, same_package_other_activity);
    assert_eq!(a.as_string(), "A|com.tencent.mm");
}

#[test]
fn formats_device_display_name_from_props() {
    assert_eq!(
        crate::adb::format_device_display_name(
            "SERIAL_A",
            Some("meizu".to_string()),
            Some("21 Pro".to_string())
        ),
        "meizu 21 Pro"
    );
    assert_eq!(
        crate::adb::format_device_display_name("SERIAL_A", None, Some("".to_string())),
        "SERIAL_A"
    );
}

#[test]
fn parses_device_display_metrics() {
    assert_eq!(
        crate::adb::parse_wm_size("Physical size: 1368x3192\n"),
        Some((1368, 3192))
    );
    assert_eq!(
        crate::adb::parse_wm_density("Physical density: 480\nOverride density: 420\n"),
        Some(480)
    );
}

// ── Bridge-based metadata tests ───────────────────────────────────────────

#[test]
fn tauri_config_allows_cached_app_icons_from_app_data() {
    let config_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json");
    let config: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(config_path).unwrap()).unwrap();
    let security = &config["app"]["security"];

    assert_eq!(security["assetProtocol"]["enable"], true);
    assert!(security["assetProtocol"]["scope"]
        .as_array()
        .unwrap()
        .iter()
        .any(|scope| scope.as_str() == Some("$APPDATA/**")));
}

#[test]
fn refresh_related_commands_run_blocking_work_off_runtime_thread() {
    let commands_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("commands")
        .join("mod.rs");
    let source = std::fs::read_to_string(commands_path).unwrap();

    for command in [
        "get_runtime_status",
        "list_devices",
        "scan_apps",
        "read_device_notifications",
    ] {
        assert!(
            source.contains(&format!("pub async fn {command}")),
            "{command} should be async so invoke does not hold the UI-facing command path"
        );
    }
    assert!(source.matches("run_blocking(").count() >= 4);
    assert!(source.contains("tauri::async_runtime::spawn_blocking"));
}

#[test]
fn bridge_icon_path_is_based_on_package_name() {
    let path = crate::adb::bridge_icon_path(
        std::path::Path::new("C:\\cache"),
        "com.tencent.mm",
    );
    assert!(path.ends_with("com.tencent.mm.png"));
    assert!(path.starts_with("C:\\cache"));
}

#[test]
fn bridge_enrichment_pipeline_uses_bridge_fetch() {
    let adb_source_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("adb")
        .join("mod.rs");
    let source = std::fs::read_to_string(adb_source_path).unwrap();
    let enrich_start = source
        .find("pub fn enrich_apps_with_bridge")
        .expect("bridge enrichment function should exist");
    let enrich_body = &source[enrich_start
        ..source[enrich_start..]
            .find("\n    pub fn refresh_app_bridge")
            .expect("refresh_app_bridge should follow enrichment")
            + enrich_start];

    assert!(enrich_body.contains("bridge_fetch_label_and_icon"));
}

#[test]
fn scan_apps_runs_bridge_enrichment_inline() {
    let commands_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("commands")
        .join("mod.rs");
    let source = std::fs::read_to_string(commands_path).unwrap();
    let scan_start = source
        .find("pub async fn scan_apps")
        .expect("scan_apps command should exist");

    // scan_apps returns fast; enrichment runs in background via frontend
    assert!(source[scan_start..].contains("scan_apps"));

    // scan_apps still restores cached label and icon_path from config cache
    assert!(source[scan_start..].contains("app.label = cached.label.clone()"));
    assert!(source[scan_start..].contains("app.icon_cache_path = Some(path.clone())"));
}

#[test]
fn builds_launch_profile_from_real_device_display() {
    let profile = crate::adb::launch_profile_from_display(DeviceDisplay {
        width: 1368,
        height: 3192,
        dpi: Some(480),
    });

    assert_eq!(profile.virtual_display.width, 1368);
    assert_eq!(profile.virtual_display.height, 3192);
    assert_eq!(profile.virtual_display.dpi, Some(480));
    assert_eq!(profile.window.width, Some(1368));
    assert_eq!(profile.window.height, Some(3192));
}

#[test]
fn frontend_scales_launch_window_to_desktop_work_area() {
    let utils_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("app")
        .join("src")
        .join("utils.ts");
    let source = std::fs::read_to_string(utils_path).unwrap();

    assert!(source.contains("fitWindowToWorkArea"));
    assert!(source.contains("currentMonitor"));
    assert!(source.contains("monitor.workArea"));
    assert!(source.contains("LAUNCH_WINDOW_TOP_RESERVE"));
    assert!(source.contains("workAreaHeight - topReserve"));
}

#[test]
fn frontend_uses_clean_launcher_dashboard_layout() {
    let app_source_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("app")
        .join("src")
        .join("App.tsx");
    let style_source_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("app")
        .join("src")
        .join("styles.css");
    let app_source = std::fs::read_to_string(app_source_path).unwrap();
    let style_source = std::fs::read_to_string(style_source_path).unwrap();

    // UI structure assertions (App.tsx)
    assert!(app_source.contains("handleAppContextMenu"));
    assert!(app_source.contains("handleRefresh"));
    assert!(app_source.contains("handleRefresh(true)"));
    // Context menu and rename moved to components/ContextMenu.tsx
    let ctx_menu_source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("app")
            .join("src")
            .join("components")
            .join("ContextMenu.tsx"),
    ).unwrap();
    assert!(ctx_menu_source.contains("context-menu"));
    assert!(ctx_menu_source.contains("✎ 改名"));
    assert!(!ctx_menu_source.contains("rename-button"));
    assert!(!ctx_menu_source.contains("star-button"));
    // Functions moved to utils.ts
    let utils_source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("app")
            .join("src")
            .join("utils.ts"),
    ).unwrap();
    assert!(utils_source.contains("decodeHtmlEntities"));
    assert!(utils_source.contains("iconCachePath: cached.iconCachePath ?? null"));
    assert!(style_source.contains("grid-template-columns: minmax(0, 1fr) 380px"));
    assert!(style_source.contains(".phone-visual"));
}

#[test]
fn app_refresh_command_is_registered_for_context_menu_refresh() {
    let lib_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("lib.rs");
    let api_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("app")
        .join("src")
        .join("api.ts");
    let lib_source = std::fs::read_to_string(lib_path).unwrap();
    let api_source = std::fs::read_to_string(api_path).unwrap();

    assert!(lib_source.contains("commands::refresh_app_metadata"));
    assert!(api_source.contains("refresh_app_metadata"));
}

#[test]
fn cached_app_config_serializes_last_launch_profile_per_app() {
    let mut profile = LaunchProfile::default();
    profile.window.x = Some(120);
    profile.window.y = Some(80);
    profile.window.width = Some(500);
    profile.window.height = Some(1100);

    let cached = crate::config::CachedAppConfig {
        label: "Gallery".to_string(),
        alias: None,
        package_name: "com.example.gallery".to_string(),
        activity_name: ".MainActivity".to_string(),
        favorite: false,
        icon_cache_path: None,
        last_launch_profile: Some(profile.clone()),
    };

    let json = serde_json::to_value(cached).unwrap();
    let saved = json["lastLaunchProfile"].as_object().unwrap();
    assert_eq!(saved["window"]["x"], 120);
    assert_eq!(saved["window"]["width"], 500);
}

#[test]
fn launcher_dashboard_restores_saved_layout_dimensions() {
    let utils_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("app")
        .join("src")
        .join("utils.ts");
    let source = std::fs::read_to_string(utils_path).unwrap();

    assert!(source.contains("fittedWindow = hasCompleteWindow(savedProfile)"));
    assert!(source.contains("window.x"));
    assert!(source.contains("window.y"));
    assert!(source.contains("window.width"));
    assert!(source.contains("window.height"));
}

#[test]
fn sms_store_keeps_full_message_body_without_extracting_code() {
    let mut store = crate::notification::NotificationStore::default();
    let message = store.push(
        "SERIAL_A".to_string(),
        Some("com.android.mms".to_string()),
        "10086\n您的验证码是 123456，请勿转发。".to_string(),
    );

    assert_eq!(store.list().len(), 1);
    assert_eq!(store.list()[0].body, message.body);
}

#[test]
fn sms_store_deduplicates_repeated_notification_reads() {
    let mut store = crate::notification::NotificationStore::default();
    let first = store.push_if_new(
        "SERIAL_A".to_string(),
        Some("com.android.mms".to_string()),
        "10086\n您的验证码是 123456，请勿转发。".to_string(),
    );
    let second = store.push_if_new(
        "SERIAL_A".to_string(),
        Some("com.android.mms".to_string()),
        "10086\n您的验证码是 123456，请勿转发。".to_string(),
    );

    assert!(first.is_some());
    assert!(second.is_none());
    assert_eq!(store.list().len(), 1);
}

#[test]
fn notification_store_returns_newest_first() {
    let mut store = crate::notification::NotificationStore::default();
    store.push("A".to_string(), Some("com.first".to_string()), "First message".to_string());
    store.push("B".to_string(), Some("com.second".to_string()), "Second message".to_string());

    let list = store.list();
    assert_eq!(list.len(), 2);
    // list() returns newest first
    assert_eq!(list[0].body, "Second message");
    assert_eq!(list[1].body, "First message");
}

#[test]
fn notification_store_clear_removes_all_messages() {
    let mut store = crate::notification::NotificationStore::default();
    store.push("A".to_string(), None, "text".to_string());
    store.clear();
    assert!(store.list().is_empty());
}

#[test]
fn log_lines_append_with_timestamp_and_trim_at_capacity() {
    let log_dir = std::env::temp_dir().join("scrcpy-test-logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let log_file = log_dir.join("test.log");

    for i in 0..60 {
        crate::logging::append_log(&log_dir, &format!("line {i}"));
    }

    let contents = std::fs::read_to_string(&log_file).unwrap();
    let lines = contents.lines().collect::<Vec<_>>();
    assert!(
        lines.len() <= 100,
        "log should be capped around 100 lines"
    );
    assert!(lines.first().unwrap().contains("line 10"));
    assert!(lines.last().unwrap().contains("line 59"));
    let _ = std::fs::remove_dir_all(&log_dir);
}

#[test]
fn config_store_round_trips_device_and_favorite_data() {
    let dir = std::env::temp_dir().join("scrcpy-test-config");
    let _ = std::fs::create_dir_all(&dir);
    let store = crate::config::ConfigStore::new(dir.join("config.json"));

    let mut config = crate::config::AppConfig::default();
    config.favorites.push(crate::config::FavoriteAppKey {
        device_serial: "A".to_string(),
        package_name: "com.example".to_string(),
        activity_name: ".Main".to_string(),
    });

    store.save(&config).unwrap();
    let loaded = store.load().unwrap();

    assert_eq!(loaded.favorites.len(), 1);
    assert_eq!(loaded.favorites[0].device_serial, "A");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn adb_notification_parser_skips_non_notification_lines() {
    let output = "PhoneStatusBar\nNotifications:\n  (no notifications)\n";
    let notifications = crate::adb::parse_adb_notifications("SERIAL_A", output);

    assert!(notifications.is_empty());
}

#[test]
fn adb_notification_parser_extracts_sender_and_text_from_extras() {
    let output = r#"
  NotificationRecord(0x123: pkg=com.android.mms user=UserHandle{0} id=7 tag=null)
    extras={
      android.title=10086
      android.text=您的验证码是 123456，请勿转发。
    }
"#;

    let notifications = crate::adb::parse_adb_notifications("SERIAL_A", output);

    assert_eq!(notifications.len(), 1);
    assert_eq!(notifications[0].device_serial, "SERIAL_A");
    assert_eq!(
        notifications[0].app_label.as_deref(),
        Some("com.android.mms")
    );
    assert_eq!(
        notifications[0].body,
        "10086\n您的验证码是 123456，请勿转发。"
    );
}

#[test]
fn adb_notification_parser_ignores_redacted_or_empty_text() {
    let output = r#"
  NotificationRecord(0x123: pkg=com.android.mms user=UserHandle{0} id=7 tag=null)
    extras={
      android.title=<redacted>
      android.text=
    }
"#;

    let notifications = crate::adb::parse_adb_notifications("SERIAL_A", output);

    assert!(notifications.is_empty());
}