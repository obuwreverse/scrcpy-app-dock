use crate::models::{AppEntry, DeviceDisplay, DeviceInfo, DeviceState, LaunchProfile};

#[test]
fn app_entry_serializes_with_device_identity() {
    let app = AppEntry {
        device_serial: "SERIAL_A".to_string(),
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

#[test]
fn parses_aapt_badging_label_and_icon() {
    let output = "\
package: name='com.example' versionCode='1'\n\
application-label:'Example'\n\
application-label-zh-CN:'示例应用'\n\
application-icon-480:'res/mipmap-xxhdpi/icon.png'\n";

    let badging = crate::adb::parse_aapt_badging(output);

    assert_eq!(badging.label.as_deref(), Some("示例应用"));
    assert_eq!(
        badging.icon_path.as_deref(),
        Some("res/mipmap-xxhdpi/icon.png")
    );
}

#[test]
fn parses_adaptive_icon_resource_ids_from_xmltree() {
    let output = "\
N: android=http://schemas.android.com/apk/res/android\n\
  E: adaptive-icon (line=2)\n\
    E: background (line=3)\n\
      A: android:drawable(0x01010199)=@0x7f0804bd\n\
    E: foreground (line=4)\n\
      A: android:drawable(0x01010199)=@0x7f0804bf\n";

    let ids = crate::adb::parse_xmltree_resource_ids(output);

    assert_eq!(ids, vec!["0x7f0804bd", "0x7f0804bf"]);
}

#[test]
fn parses_aapt2_resource_files_for_obfuscated_launcher_pngs() {
    let output = "\
    resource 0x7f0804bd drawable/ic_launcher_background\n\
      () (file) res/3Nz.xml type=XML\n\
    resource 0x7f0804be drawable/ic_launcher_component\n\
      (xxhdpi) (file) res/IkF.png type=PNG\n\
    resource 0x7f0804bf drawable/ic_launcher_foreground_heybox\n\
      (anydpi-v24) (file) res/IS0.xml type=XML\n";

    let resources = crate::adb::parse_aapt2_resource_files(output);

    assert_eq!(resources.len(), 3);
    assert_eq!(resources[1].name, "drawable/ic_launcher_component");
    assert_eq!(resources[1].path, "res/IkF.png");
    assert_eq!(resources[1].file_type, "PNG");
}

#[test]
fn parses_vector_xmltree_for_svg_icon_cache() {
    let output = "\
N: android=http://schemas.android.com/apk/res/android\n\
  E: vector (line=5)\n\
    A: android:viewportWidth(0x01010402)=(type 0x4)0x42d80000\n\
    A: android:viewportHeight(0x01010403)=(type 0x4)0x42d80000\n\
    E: group (line=7)\n\
      A: android:translateX(0x0101045a)=(type 0x4)0x41200000\n\
      A: android:translateY(0x0101045b)=(type 0x4)0x41a00000\n\
      E: path (line=13)\n\
        A: android:fillColor(0x01010404)=(type 0x1d)0xff393c3f\n\
        A: android:pathData(0x01010405)=\"M0,0h10v10h-10z\"\n";

    let vector = crate::adb::parse_vector_xmltree(output).unwrap();

    assert_eq!(vector.viewport_width, 108.0);
    assert_eq!(vector.viewport_height, 108.0);
    assert_eq!(vector.paths[0].fill_color, "#393c3f");
    assert_eq!(vector.paths[0].path_data, "M0,0h10v10h-10z");
    assert_eq!(vector.paths[0].translate_x, 10.0);
    assert_eq!(vector.paths[0].translate_y, 20.0);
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
    assert_eq!(profile.window.width, Some(547));
    assert_eq!(profile.window.height, Some(1277));
}

#[test]
fn detects_virtual_display_support_from_help() {
    assert!(crate::scrcpy::help_supports_virtual_display(
        "--new-display[=[<width>x<height>][/<dpi>]]\n--start-app=name"
    ));
    assert!(!crate::scrcpy::help_supports_virtual_display(
        "--window-title=text\n--start-app=name"
    ));
}

#[test]
fn layout_config_serializes_device_scoped_items() {
    let layout = crate::config::LayoutConfig {
        id: "layout-1".to_string(),
        name: "Work".to_string(),
        items: vec![crate::config::LayoutItemConfig {
            device_serial: "SERIAL_A".to_string(),
            package_name: "com.tencent.mm".to_string(),
            activity_name: ".ui.LauncherUI".to_string(),
            title: "WeChat".to_string(),
            profile: LaunchProfile::default(),
        }],
    };

    let json = serde_json::to_string(&layout).unwrap();
    assert!(json.contains("SERIAL_A"));
    assert!(json.contains("com.tencent.mm"));
}

#[test]
fn sms_store_keeps_full_message_body_without_extracting_code() {
    let mut store = crate::notification::NotificationStore::default();
    let message = store.push(
        "SERIAL_A".to_string(),
        Some("短信".to_string()),
        "验证码 123456，5 分钟内有效".to_string(),
    );

    assert_eq!(message.body, "验证码 123456，5 分钟内有效");
    assert_eq!(store.list()[0].body, message.body);
}

#[test]
fn sms_store_deduplicates_repeated_notification_reads() {
    let mut store = crate::notification::NotificationStore::default();
    let first = store.push_if_new(
        "SERIAL_A".to_string(),
        Some("短信".to_string()),
        "验证码 123456，5 分钟内有效".to_string(),
    );
    let second = store.push_if_new(
        "SERIAL_A".to_string(),
        Some("短信".to_string()),
        "验证码 123456，5 分钟内有效".to_string(),
    );

    assert!(first.is_some());
    assert!(second.is_none());
    assert_eq!(store.list().len(), 1);
}

#[test]
fn parses_readable_adb_notification_text() {
    let output = r#"
  NotificationRecord(0x123: pkg=com.android.mms user=UserHandle{0} id=7 tag=null)
    extras={
      android.title=10086
      android.text=您的验证码是 123456，请勿转发。
    }
  NotificationRecord(0x456: pkg=com.example.empty user=UserHandle{0} id=8 tag=null)
    extras={
      android.title=无内容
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
