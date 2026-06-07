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

#[test]
fn parses_meizu_online_app_metadata() {
    let html = r#"
<html>
  <head><title>Flyme 软件商店-小黑盒</title></head>
  <body>
    <span>com.max.xiaoheihe</span>
    <img src="https://image-res.mzres.com/image/abc/icon.png" />
    <h3>小黑盒</h3>
  </body>
</html>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::Meizu,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
    assert_eq!(
        metadata.icon_url.as_deref(),
        Some("https://image-res.mzres.com/image/abc/icon.png")
    );
}

#[test]
fn parses_xiaomi_online_app_metadata() {
    let html = r#"
<div>
  <span>com.max.xiaoheihe</span>
  <img alt="小米应用商店" src="//static.g.mi.com/store-logo.png" />
  <img alt="小黑盒" src="//file.market.xiaomi.com/thumbnail/png/l114/AppStore/abc" />
  <h3>小黑盒</h3>
  <p>包名</p><p>com.max.xiaoheihe</p>
</div>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::Xiaomi,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
    assert_eq!(
        metadata.icon_url.as_deref(),
        Some("https://file.market.xiaomi.com/thumbnail/png/l114/AppStore/abc")
    );
}

#[test]
fn parses_xiaomi_real_icon_node_instead_of_generic_thumbnail() {
    let html = r#"
<div>
  <span>com.max.xiaoheihe</span>
  <img src="http://t1.market.xiaomi.com/thumbnail/webp/l90q80/AppStore/generic" />
  <div><img class="yellow-flower" src="http://file.market.xiaomi.com/thumbnail/PNG/l114/AppStore/0017f7ed2f4f14342967c8bea6fdee06bc00a7fee" alt="小黑盒" width="114" height="114"></div>
  <h3>小黑盒</h3>
</div>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::Xiaomi,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
    assert_eq!(
        metadata.icon_url.as_deref(),
        Some("http://file.market.xiaomi.com/thumbnail/PNG/l114/AppStore/0017f7ed2f4f14342967c8bea6fdee06bc00a7fee")
    );
}

#[test]
fn xiaomi_online_label_prefers_app_title_near_matching_icon_alt() {
    let html = r#"
<div>
  <span>com.max.xiaoheihe</span>
  <h3>精品推荐</h3>
  <img class="yellow-flower" src="http://file.market.xiaomi.com/thumbnail/PNG/l114/AppStore/0017f7ed2f4f14342967c8bea6fdee06bc00a7fee" alt="小黑盒" width="114" height="114">
  <div><h3>小黑盒</h3></div>
</div>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::Xiaomi,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
}

#[test]
fn xiaomi_online_metadata_does_not_use_unlabeled_generic_icon() {
    let html = r#"
<div>
  <span>com.max.xiaoheihe</span>
  <img src="http://t1.market.xiaomi.com/thumbnail/webp/l90q80/AppStore/generic" />
  <h3>小黑盒</h3>
</div>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::Xiaomi,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
    assert_eq!(metadata.icon_url, None);
}

#[test]
fn parses_myapp_online_app_metadata_with_relative_icon_url() {
    let html = r#"
<main>
  <span>com.max.xiaoheihe</span>
  <img alt="小黑盒2026官方新版图标" src="//pp.myapp.com/ma_icon/0/icon_123.png" />
  <h1>小黑盒</h1>
</main>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::Myapp,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
    assert_eq!(
        metadata.icon_url.as_deref(),
        Some("https://pp.myapp.com/ma_icon/0/icon_123.png")
    );
}

#[test]
fn parses_myapp_real_picture_icon_node() {
    let html = r#"
<main>
  <span>com.max.xiaoheihe</span>
  <picture><img loading="lazy" alt="小黑盒2026官方新版图标" src="https://pp.myapp.com/ma_icon/0/icon_52502856_1780035343/256" class="jsx-1229924338 GameIcon_icon__vL1er"></picture>
  <h1>小黑盒</h1>
</main>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::Myapp,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
    assert_eq!(
        metadata.icon_url.as_deref(),
        Some("https://pp.myapp.com/ma_icon/0/icon_52502856_1780035343/256")
    );
}

#[test]
fn myapp_online_label_prefers_app_h1_near_game_icon() {
    let html = r#"
<main>
  <span>com.max.xiaoheihe</span>
  <h1>热门游戏</h1>
  <picture><img loading="lazy" alt="小黑盒2026官方新版图标" src="https://pp.myapp.com/ma_icon/0/icon_52502856_1780035343/256" class="jsx-1229924338 GameIcon_icon__vL1er"></picture>
  <div><h1>小黑盒</h1></div>
</main>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::Myapp,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
}

#[test]
fn parses_meizu_real_app_img_node() {
    let html = r#"
<body>
  <span>com.max.xiaoheihe</span>
  <div><img class="app_img" src="http://pp.myapp.com/ma_icon/0/icon_52502856_1780035343/256"></div>
  <h3>小黑盒</h3>
</body>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::Meizu,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
    assert_eq!(
        metadata.icon_url.as_deref(),
        Some("http://pp.myapp.com/ma_icon/0/icon_52502856_1780035343/256")
    );
}

#[test]
fn meizu_online_label_prefers_h3_near_app_img() {
    let html = r#"
<body>
  <span>com.max.xiaoheihe</span>
  <h3>热门应用</h3>
  <div><img class="app_img" src="http://pp.myapp.com/ma_icon/0/icon_52502856_1780035343/256"></div>
  <div><h3>小黑盒</h3></div>
</body>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::Meizu,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
}

#[test]
fn parses_google_play_itemprop_image_icon_node() {
    let html = r#"
<body>
  <span>com.max.xiaoheihe</span>
  <img src="https://play-lh.googleusercontent.com/1LIPMuG3sO9rywVaNf_vLk7GVulsv_7zKGK9NIsFlNuttOCdkHKL2Ho-le7d0MKJOfQ=w240-h480-rw" srcset="https://play-lh.googleusercontent.com/1LIPMuG3sO9rywVaNf_vLk7GVulsv_7zKGK9NIsFlNuttOCdkHKL2Ho-le7d0MKJOfQ=w480-h960-rw 2x" class="T75of nm4vBd arM4bb" aria-hidden="true" alt="图标图片" itemprop="image">
  <h1>小黑盒</h1>
</body>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::GooglePlay,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
    assert_eq!(
        metadata.icon_url.as_deref(),
        Some("https://play-lh.googleusercontent.com/1LIPMuG3sO9rywVaNf_vLk7GVulsv_7zKGK9NIsFlNuttOCdkHKL2Ho-le7d0MKJOfQ=w240-h480-rw")
    );
}

#[test]
fn google_play_online_label_prefers_h1_near_itemprop_icon() {
    let html = r#"
<body>
  <span>com.max.xiaoheihe</span>
  <h1>Google Play</h1>
  <img src="https://play-lh.googleusercontent.com/1LIPMuG3sO9rywVaNf_vLk7GVulsv_7zKGK9NIsFlNuttOCdkHKL2Ho-le7d0MKJOfQ=w240-h480-rw" class="T75of nm4vBd arM4bb" alt="图标图片" itemprop="image">
  <div><h1><span>小黑盒</span></h1></div>
</body>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::GooglePlay,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
}

#[test]
fn decodes_numeric_html_entities_in_online_app_metadata() {
    let html = r#"
<main>
  <span>com.example.demo</span>
  <img src="//pp.myapp.com/ma_icon/0/icon_123.png" />
  <h1>&#x5c0f;&#40657;&#x76d2;</h1>
</main>
"#;

    let metadata = crate::adb::parse_online_app_metadata_source(
        crate::adb::OnlineAppMetadataSource::Myapp,
        html,
    )
    .unwrap();

    assert_eq!(metadata.label.as_deref(), Some("小黑盒"));
}

#[test]
fn online_store_html_must_match_requested_package() {
    let generic_html = r#"
<main>
  <h1>魅族应用商店</h1>
  <img src="https://image-res.mzres.com/image/common/icon.png" />
</main>
"#;

    assert!(!crate::adb::online_metadata_page_matches_package(
        generic_html,
        "com.max.xiaoheihe"
    ));
}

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
fn package_with_cached_icons_does_not_need_online_metadata() {
    let apps = vec![AppEntry {
        device_serial: "SERIAL_A".to_string(),
        label: "Example".to_string(),
        alias: None,
        package_name: "com.example".to_string(),
        activity_name: ".Main".to_string(),
        favorite: false,
        icon_cache_path: Some("C:\\cached\\icon.png".to_string()),
        launch_defaults: LaunchProfile::default(),
    }];

    assert!(!crate::adb::package_needs_online_metadata(
        &apps,
        "com.example"
    ));
}

#[test]
fn app_scan_metadata_enrichment_includes_apk_fallback() {
    let adb_source_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("adb")
        .join("mod.rs");
    let source = std::fs::read_to_string(adb_source_path).unwrap();
    let enrich_start = source
        .find("pub fn enrich_apps_with_online_metadata")
        .expect("metadata enrichment function should exist");
    let enrich_body = &source[enrich_start
        ..source[enrich_start..]
            .find("\n    fn read_prop")
            .expect("read_prop should follow metadata enrichment")
            + enrich_start];

    // APK fallback is now part of batch enrichment for packages that
    // still lack cached metadata after online store scraping
    assert!(enrich_body.contains("cache_package_apk_metadata"));
}

#[test]
fn apk_fallback_parses_adaptive_icon_drawable_references() {
    let xmltree = r#"
N: android=http://schemas.android.com/apk/res/android
  E: adaptive-icon (line=2)
    E: background (line=3)
      A: android:drawable(0x01010199)=@0x7f0e0003
    E: foreground (line=4)
      A: android:drawable(0x01010199)=@0x7f0e0004
"#;

    let icon = crate::adb::parse_adaptive_icon_drawable_refs(xmltree).unwrap();

    assert_eq!(icon.background.as_deref(), Some("0x7f0e0003"));
    assert_eq!(icon.foreground.as_deref(), Some("0x7f0e0004"));
}

#[test]
fn apk_fallback_resolves_best_density_resource_file() {
    let resources = r#"
    resource 0x7f0e0003 mipmap/ic_tb_app_background
      () (file) res/5b_.webp
      (xhdpi) (file) res/5yw.webp
    resource 0x7f0e0004 mipmap/ic_tb_app_foreground
      () (file) res/nMa.webp
      (xhdpi) (file) res/CEM.webp
"#;

    assert_eq!(
        crate::adb::resolve_resource_file_path(resources, "0x7f0e0003").as_deref(),
        Some("res/5yw.webp")
    );
    assert_eq!(
        crate::adb::resolve_resource_file_path(resources, "0x7f0e0004").as_deref(),
        Some("res/CEM.webp")
    );
}

#[test]
fn forced_apk_refresh_uses_unique_icon_cache_paths() {
    let stable = crate::adb::apk_icon_cache_file_name("png", false);
    let forced_a = crate::adb::apk_icon_cache_file_name("png", true);
    let forced_b = crate::adb::apk_icon_cache_file_name("png", true);

    assert_eq!(stable, "online-icon-apk.png");
    assert!(forced_a.starts_with("online-icon-apk-"));
    assert!(forced_a.ends_with(".png"));
    assert_ne!(forced_a, forced_b);
}

#[test]
fn app_scan_restores_cached_labels_and_icons_and_enrichment_moved_to_frontend() {
    let commands_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("commands")
        .join("mod.rs");
    let source = std::fs::read_to_string(commands_path).unwrap();
    let scan_start = source
        .find("pub async fn scan_apps")
        .expect("scan_apps command should exist");

    // scan_apps returns fast (no inline enrichment) — the frontend runs
    // metadata refresh in parallel after the app list renders
    assert!(!source[scan_start..].contains("enrich_apps_with_online_metadata"));

    // scan_apps does restore cached label and icon_path from config cache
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
    let app_source_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("app")
        .join("src")
        .join("App.tsx");
    let source = std::fs::read_to_string(app_source_path).unwrap();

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

    assert!(app_source.contains("device-card"));
    assert!(app_source.contains("workspace-grid"));
    assert!(app_source.contains("context-menu"));
    assert!(app_source.contains("handleAppContextMenu"));
    assert!(app_source.contains(">改名<"));
    assert!(!app_source.contains("rename-button"));
    assert!(!app_source.contains("star-button"));
    assert!(app_source.contains("decodeHtmlEntities"));
    assert!(app_source.contains("handleRefresh"));
    assert!(app_source.contains("handleRefresh(true)"));
    assert!(app_source.contains("iconCachePath: cached.iconCachePath ?? null"));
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
fn context_menu_offers_store_and_apk_metadata_refresh_actions() {
    let app_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("app")
        .join("src")
        .join("App.tsx");
    let api_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("app")
        .join("src")
        .join("api.ts");
    let app_source = std::fs::read_to_string(app_path).unwrap();
    let api_source = std::fs::read_to_string(api_path).unwrap();

    assert!(!app_source.contains(">刷新</button>"));
    assert!(app_source.contains("由应用商店刷新"));
    assert!(app_source.contains("由 APK 刷新"));
    assert!(app_source.contains("refreshOneApp(appContextMenu.app, \"store\")"));
    assert!(app_source.contains("refreshOneApp(appContextMenu.app, \"apk\")"));
    assert!(api_source.contains("source: \"store\" | \"apk\""));
    assert!(api_source.contains("{ deviceSerial, app, source }"));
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
        activity_name: ".Main".to_string(),
        favorite: false,
        icon_cache_path: None,
        last_launch_profile: Some(profile),
    };

    let json = serde_json::to_value(cached).unwrap();

    assert_eq!(json["lastLaunchProfile"]["window"]["x"], 120);
    assert_eq!(json["lastLaunchProfile"]["window"]["height"], 1100);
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
fn identifies_only_probable_sms_notification_sources() {
    assert!(crate::notification::is_probable_sms_source(Some(
        "com.android.mms"
    )));
    assert!(crate::notification::is_probable_sms_source(Some(
        "com.google.android.apps.messaging"
    )));
    assert!(!crate::notification::is_probable_sms_source(Some(
        "com.tencent.mm"
    )));
    assert!(!crate::notification::is_probable_sms_source(Some(
        "com.tencent.mobileqq"
    )));
    assert!(!crate::notification::is_probable_sms_source(None));
}

#[test]
fn process_manager_prunes_exited_windows_from_running_list() {
    let adapter = crate::scrcpy::ScrcpyAdapter::new(
        std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .to_string(),
    );
    let mut manager = crate::process::ProcessManager::default();
    let request = crate::models::LaunchRequest {
        device_serial: "SERIAL_A".to_string(),
        package_name: "pkg".to_string(),
        activity_name: ".Main".to_string(),
        title: "App".to_string(),
        profile: LaunchProfile::default(),
    };

    let launched = manager
        .launch(&adapter, request, "Device".to_string(), None)
        .unwrap();

    assert_eq!(manager.list().len(), 1);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(
        manager.list().is_empty(),
        "exited child process should disappear from running window list; launched pid={}",
        launched.pid
    );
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
