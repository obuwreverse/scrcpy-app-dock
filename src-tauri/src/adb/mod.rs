use crate::error::{AppError, AppResult};
use crate::models::{AppEntry, DeviceDisplay, DeviceInfo, DeviceState, LaunchProfile};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub struct AdbAdapter {
    adb_path: String,
}

pub(crate) const ONLINE_METADATA_PARSER_VERSION: u32 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbNotification {
    pub device_serial: String,
    pub app_label: Option<String>,
    pub body: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum OnlineAppMetadataSource {
    Meizu,
    Xiaomi,
    Myapp,
    GooglePlay,
    ApkFallback,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OnlineAppMetadata {
    pub parser_version: u32,
    pub source: OnlineAppMetadataSource,
    pub label: Option<String>,
    pub icon_url: Option<String>,
    pub icon_cache_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMetadataRefreshSource {
    Store,
    Apk,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HtmlImageCandidate {
    src: String,
    alt: Option<String>,
    class_name: Option<String>,
    itemprop: Option<String>,
    offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HtmlTextCandidate {
    text: String,
    tag: String,
    offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdaptiveIconDrawableRefs {
    pub background: Option<String>,
    pub foreground: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ApkResourceValue {
    file_path: Option<String>,
    color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum AdaptiveIconLayer {
    File(String),
    Color(String),
}

impl AdbAdapter {
    pub fn new(adb_path: String) -> Self {
        Self { adb_path }
    }

    pub fn check(&self) -> AppResult<String> {
        let output = self.command().arg("version").output()?;
        if !output.status.success() {
            return Err(AppError::Message(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub fn list_devices(&self, default_serial: Option<&str>) -> AppResult<Vec<DeviceInfo>> {
        let output = self.command().arg("devices").output()?;
        if !output.status.success() {
            return Err(AppError::Message(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        let mut devices =
            parse_adb_devices(&String::from_utf8_lossy(&output.stdout), default_serial);

        for device in devices.iter_mut() {
            if device.state != DeviceState::Connected {
                continue;
            }

            device.manufacturer = self.read_prop(&device.serial, "ro.product.manufacturer");
            device.model = self.read_prop(&device.serial, "ro.product.model");
            device.display_name = format_device_display_name(
                &device.serial,
                device.manufacturer.clone(),
                device.model.clone(),
            );
            device.display = self.read_display(&device.serial);
        }

        Ok(devices)
    }

    pub fn scan_apps(&self, serial: &str) -> AppResult<Vec<AppEntry>> {
        let detailed_args = [
            "-s",
            serial,
            "shell",
            "cmd",
            "package",
            "query-activities",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.LAUNCHER",
        ];
        let primary_args = [
            "-s",
            serial,
            "shell",
            "cmd",
            "package",
            "query-activities",
            "--brief",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.LAUNCHER",
        ];
        let fallback_args = [
            "-s",
            serial,
            "shell",
            "pm",
            "query-intent-activities",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.LAUNCHER",
        ];

        let launch_profile = self
            .read_display(serial)
            .map(launch_profile_from_display)
            .unwrap_or_default();

        let detailed = self.command().args(detailed_args).output()?;

        if detailed.status.success() {
            let apps = with_launch_profile(
                parse_launcher_activities(serial, &String::from_utf8_lossy(&detailed.stdout)),
                launch_profile.clone(),
            );
            if !apps.is_empty() {
                return Ok(apps);
            }
        }

        let primary = self.command().args(primary_args).output()?;

        if primary.status.success() {
            let apps = with_launch_profile(
                parse_launcher_activities(serial, &String::from_utf8_lossy(&primary.stdout)),
                launch_profile.clone(),
            );
            if !apps.is_empty() {
                return Ok(apps);
            }
        }

        let fallback = self.command().args(fallback_args).output()?;
        if !fallback.status.success() {
            return Err(AppError::Message(
                String::from_utf8_lossy(&fallback.stderr).to_string(),
            ));
        }

        Ok(with_launch_profile(
            parse_launcher_activities(serial, &String::from_utf8_lossy(&fallback.stdout)),
            launch_profile,
        ))
    }

    pub fn reverse_tcp(&self, serial: &str, port: u16) -> AppResult<()> {
        let endpoint = format!("tcp:{port}");
        let output = self
            .command()
            .args(["-s", serial, "reverse", &endpoint, &endpoint])
            .output()?;

        if !output.status.success() {
            return Err(AppError::Message(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        Ok(())
    }

    pub fn read_notifications(&self, serial: &str) -> AppResult<Vec<AdbNotification>> {
        let output = self
            .command()
            .args([
                "-s",
                serial,
                "shell",
                "dumpsys",
                "notification",
                "--noredact",
            ])
            .output()?;

        let output = if output.status.success() {
            output
        } else {
            let fallback = self
                .command()
                .args(["-s", serial, "shell", "dumpsys", "notification"])
                .output()?;
            if !fallback.status.success() {
                return Err(AppError::Message(
                    String::from_utf8_lossy(&fallback.stderr).to_string(),
                ));
            }
            fallback
        };

        Ok(parse_adb_notifications(
            serial,
            &String::from_utf8_lossy(&output.stdout),
        ))
    }

    pub fn enrich_apps_with_online_metadata(
        &self,
        serial: &str,
        apps: &mut [AppEntry],
        cache_dir: &Path,
        aapt_path: &str,
    ) {
        self.enrich_apps_from_online_metadata(serial, apps, cache_dir, aapt_path);
    }

    pub fn refresh_app_metadata(
        &self,
        serial: &str,
        app: &AppEntry,
        cache_dir: &Path,
        aapt_path: &str,
        source: AppMetadataRefreshSource,
    ) -> AppEntry {
        let package_dir = package_metadata_dir(cache_dir, serial, &app.package_name);
        let mut refreshed = app.clone();

        match source {
            AppMetadataRefreshSource::Store if !app.package_name.starts_with("com.android.") => {
                let client = reqwest::blocking::Client::builder()
                    .timeout(Duration::from_secs(2))
                    .user_agent("scrcpy-app-dock/0.1")
                    .build()
                    .ok();
                if let Some(client) = client.as_ref() {
                    if let Some(metadata) = cache_package_online_metadata_with_client(
                        client,
                        &app.package_name,
                        &package_dir,
                    ) {
                        apply_metadata_to_app(&mut refreshed, metadata);
                    }
                }
            }
            AppMetadataRefreshSource::Store => {}
            AppMetadataRefreshSource::Apk if !aapt_path.is_empty() => {
                if let Some(metadata) = cache_package_apk_metadata(
                    &self.adb_path,
                    aapt_path,
                    serial,
                    &app.package_name,
                    &package_dir,
                    true,
                ) {
                    apply_metadata_to_app(&mut refreshed, metadata);
                }
            }
            AppMetadataRefreshSource::Apk => {}
        }

        refreshed
    }

    fn enrich_apps_from_online_metadata(
        &self,
        serial: &str,
        apps: &mut [AppEntry],
        cache_dir: &Path,
        aapt_path: &str,
    ) {
        cleanup_legacy_device_metadata_dirs(cache_dir, serial, apps);

        // Phase 1: HTML scraping for packages that need it
        let packages_needing_fetch: Vec<String> = {
            let mut seen = std::collections::BTreeSet::new();
            apps.iter()
                .map(|app| app.package_name.clone())
                .filter(|name| seen.insert(name.clone()))
                .filter(|name| !name.starts_with("com.android."))
                .filter(|name| package_needs_online_metadata(apps, name))
                .filter(|name| {
                    let package_dir = package_metadata_dir(cache_dir, serial, name);
                    read_cached_online_metadata(&package_dir).is_none()
                })
                .collect()
        };

        if !packages_needing_fetch.is_empty() {
            let shared_client = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(2))
                .user_agent("scrcpy-app-dock/0.1")
                .build()
                .ok();
            std::thread::scope(|scope| {
                let Some(client) = shared_client.as_ref() else {
                    return;
                };
                for package_name in &packages_needing_fetch {
                    let package_dir = package_metadata_dir(cache_dir, serial, package_name);
                    scope.spawn(move || {
                        let _ = fs::create_dir_all(&package_dir);
                        cache_package_online_metadata_with_client(
                            client,
                            package_name,
                            &package_dir,
                        );
                    });
                }
            });
        }

        // Phase 2: APK fallback for packages still without cached metadata.
        // This covers com.android.* system packages as well as apps whose
        // online store scraping produced no label or icon.
        if !aapt_path.is_empty() {
            let packages_needing_apk: Vec<String> = {
                let mut seen = std::collections::BTreeSet::new();
                apps.iter()
                    .map(|app| app.package_name.clone())
                    .filter(|name| seen.insert(name.clone()))
                    .filter(|name| package_needs_online_metadata(apps, name))
                    .filter(|name| {
                        let package_dir = package_metadata_dir(cache_dir, serial, name);
                        read_cached_online_metadata(&package_dir).is_none()
                    })
                    .collect()
            };

            if !packages_needing_apk.is_empty() {
                let adb_path = &self.adb_path;
                std::thread::scope(|scope| {
                    for package_name in &packages_needing_apk {
                        let package_dir = package_metadata_dir(cache_dir, serial, package_name);
                        scope.spawn(move || {
                            let _ = cache_package_apk_metadata(
                                adb_path,
                                aapt_path,
                                serial,
                                package_name,
                                &package_dir,
                                false,
                            );
                        });
                    }
                });
            }
        }

        // Apply cached results (from Phase 1 HTML, Phase 2 APK, or pre-existing cache)
        let mut metadata_by_package = std::collections::BTreeMap::new();
        for package_name in apps.iter().map(|app| app.package_name.clone()) {
            if metadata_by_package.contains_key(&package_name) {
                continue;
            }
            let package_dir = package_metadata_dir(cache_dir, serial, &package_name);
            metadata_by_package.insert(package_name, read_cached_online_metadata(&package_dir));
        }

        for app in apps {
            let Some(Some(metadata)) = metadata_by_package.get(&app.package_name) else {
                continue;
            };

            if let Some(label) = &metadata.label {
                app.label = label.clone();
            }

            if let Some(icon_cache_path) = &metadata.icon_cache_path {
                app.icon_cache_path = Some(icon_cache_path.clone());
            }
        }
    }

    fn read_prop(&self, serial: &str, prop: &str) -> Option<String> {
        let output = self
            .command()
            .args(["-s", serial, "shell", "getprop", prop])
            .output()
            .ok()?;

        if !output.status.success() {
            return None;
        }

        let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
        (!value.is_empty()).then_some(value)
    }

    fn read_display(&self, serial: &str) -> Option<DeviceDisplay> {
        let size_output = self
            .command()
            .args(["-s", serial, "shell", "wm", "size"])
            .output()
            .ok()?;
        if !size_output.status.success() {
            return None;
        }
        let (width, height) = parse_wm_size(&String::from_utf8_lossy(&size_output.stdout))?;

        let density_output = self
            .command()
            .args(["-s", serial, "shell", "wm", "density"])
            .output()
            .ok();
        let dpi = density_output
            .filter(|output| output.status.success())
            .and_then(|output| parse_wm_density(&String::from_utf8_lossy(&output.stdout)));

        Some(DeviceDisplay { width, height, dpi })
    }

    fn command(&self) -> Command {
        hidden_command(&self.adb_path)
    }
}

pub(crate) fn package_needs_online_metadata(apps: &[AppEntry], package_name: &str) -> bool {
    apps.iter()
        .filter(|app| app.package_name == package_name)
        .any(|app| {
            app.label.trim().is_empty()
                || app
                    .icon_cache_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|path| !path.is_empty())
                    .is_none()
        })
}

fn apply_metadata_to_app(app: &mut AppEntry, metadata: OnlineAppMetadata) {
    if let Some(label) = metadata.label {
        app.label = label;
    }
    if let Some(icon_cache_path) = metadata.icon_cache_path {
        app.icon_cache_path = Some(icon_cache_path);
    }
}

fn hidden_command(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

pub fn parse_adb_devices(output: &str, default_serial: Option<&str>) -> Vec<DeviceInfo> {
    let default_identity = default_serial.map(canonical_adb_device_identity);
    let mut devices = Vec::new();

    for device in output.lines().filter_map(|line| {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("List of devices") {
            return None;
        }

        let mut parts = trimmed.split_whitespace();
        let serial = parts.next()?.to_string();
        let raw_state = parts.next().unwrap_or("offline");
        let state = match raw_state {
            "device" => DeviceState::Connected,
            "unauthorized" => DeviceState::Unauthorized,
            _ => DeviceState::Offline,
        };

        Some(DeviceInfo {
            display_name: serial.clone(),
            is_default: default_serial == Some(serial.as_str())
                || default_identity
                    .as_ref()
                    .is_some_and(|identity| identity == &canonical_adb_device_identity(&serial)),
            serial,
            model: None,
            manufacturer: None,
            display: None,
            state,
        })
    }) {
        let identity = canonical_adb_device_identity(&device.serial);
        if let Some(index) = devices.iter().position(|existing: &DeviceInfo| {
            canonical_adb_device_identity(&existing.serial) == identity
        }) {
            if prefer_adb_device(&device, &devices[index]) {
                devices[index] = device;
            } else if device.is_default {
                devices[index].is_default = true;
            }
        } else {
            devices.push(device);
        }
    }

    devices
}

pub(crate) fn canonical_adb_device_identity(serial: &str) -> String {
    let Some(rest) = serial.strip_prefix("adb-") else {
        return serial.to_string();
    };
    let Some((prefix, _)) = rest.split_once("._adb-tls-connect._tcp") else {
        return serial.to_string();
    };
    prefix
        .rsplit_once('-')
        .map(|(base, _)| base)
        .unwrap_or(prefix)
        .to_string()
}

fn prefer_adb_device(candidate: &DeviceInfo, current: &DeviceInfo) -> bool {
    adb_device_rank(candidate) > adb_device_rank(current)
}

fn adb_device_rank(device: &DeviceInfo) -> i32 {
    let mut rank = match device.state {
        DeviceState::Connected => 100,
        DeviceState::Unauthorized => 50,
        DeviceState::Offline => 0,
    };
    if !device.serial.starts_with("adb-") {
        rank += 10;
    }
    if device.is_default {
        rank += 1;
    }
    rank
}

pub fn parse_launcher_activities(device_serial: &str, output: &str) -> Vec<AppEntry> {
    if output.contains("ActivityInfo:") {
        return parse_detailed_launcher_activities(device_serial, output);
    }

    output
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || !trimmed.contains('/') {
                return None;
            }

            let component = trimmed
                .split_whitespace()
                .find(|token| token.contains('/'))
                .unwrap_or(trimmed);
            let (package_name, activity_name) = component.split_once('/')?;

            Some(AppEntry {
                device_serial: device_serial.to_string(),
                label: package_name.to_string(),
                alias: None,
                package_name: package_name.to_string(),
                activity_name: activity_name.to_string(),
                favorite: false,
                icon_cache_path: None,
                launch_defaults: LaunchProfile::default(),
            })
        })
        .collect()
}

fn parse_detailed_launcher_activities(device_serial: &str, output: &str) -> Vec<AppEntry> {
    let mut apps = Vec::new();
    let mut name: Option<String> = None;
    let mut package_name: Option<String> = None;
    let mut label: Option<String> = None;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Activity #") {
            push_detailed_app(
                device_serial,
                &mut apps,
                name.take(),
                package_name.take(),
                label.take(),
            );
            continue;
        }

        if let Some(value) = trimmed.strip_prefix("name=") {
            if name.is_none() {
                name = Some(value.trim().to_string());
            }
            continue;
        }

        if let Some(value) = trimmed.strip_prefix("packageName=") {
            if package_name.is_none() {
                package_name = Some(value.trim().to_string());
            }
            continue;
        }

        if trimmed.contains("nonLocalizedLabel=") {
            label = parse_non_localized_label(trimmed).or(label);
        }
    }

    push_detailed_app(device_serial, &mut apps, name, package_name, label);
    apps
}

fn push_detailed_app(
    device_serial: &str,
    apps: &mut Vec<AppEntry>,
    name: Option<String>,
    package_name: Option<String>,
    label: Option<String>,
) {
    let Some(package_name) = package_name else {
        return;
    };
    let Some(activity_name) = name else {
        return;
    };
    let fallback_label = package_name.clone();

    apps.push(AppEntry {
        device_serial: device_serial.to_string(),
        label: label.unwrap_or(fallback_label),
        alias: None,
        package_name,
        activity_name,
        favorite: false,
        icon_cache_path: None,
        launch_defaults: LaunchProfile::default(),
    });
}

fn parse_non_localized_label(line: &str) -> Option<String> {
    let start = line.find("nonLocalizedLabel=")? + "nonLocalizedLabel=".len();
    let rest = &line[start..];
    let end = [" icon=", " banner=", " enabled="]
        .into_iter()
        .filter_map(|marker| rest.find(marker))
        .min()
        .unwrap_or(rest.len());
    let value = rest[..end].trim();

    if value.is_empty() || value.eq_ignore_ascii_case("null") {
        None
    } else {
        Some(value.to_string())
    }
}

fn with_launch_profile(mut apps: Vec<AppEntry>, profile: LaunchProfile) -> Vec<AppEntry> {
    for app in &mut apps {
        app.launch_defaults = profile.clone();
    }
    apps
}

pub fn format_device_display_name(
    serial: &str,
    manufacturer: Option<String>,
    model: Option<String>,
) -> String {
    let display_name = [manufacturer, model]
        .into_iter()
        .flatten()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    if display_name.is_empty() {
        serial.to_string()
    } else {
        display_name
    }
}

pub fn parse_adb_notifications(device_serial: &str, output: &str) -> Vec<AdbNotification> {
    let mut notifications = Vec::new();
    let mut current_pkg: Option<String> = None;
    let mut current_title: Option<String> = None;
    let mut current_text: Option<String> = None;

    for line in output.lines() {
        let trimmed = line.trim();

        if trimmed.starts_with("NotificationRecord(") {
            push_notification(
                device_serial,
                &mut notifications,
                current_pkg.take(),
                current_title.take(),
                current_text.take(),
            );
            current_pkg = extract_notification_pkg(trimmed);
            continue;
        }

        if let Some(value) = trimmed.strip_prefix("android.title=") {
            current_title = clean_notification_value(value);
            continue;
        }

        if let Some(value) = trimmed.strip_prefix("android.text=") {
            current_text = clean_notification_value(value);
            continue;
        }

        if current_text.is_none() {
            if let Some(value) = trimmed.strip_prefix("tickerText=") {
                current_text = clean_notification_value(value);
            }
        }
    }

    push_notification(
        device_serial,
        &mut notifications,
        current_pkg,
        current_title,
        current_text,
    );

    notifications
}

pub fn parse_wm_size(output: &str) -> Option<(u32, u32)> {
    output.lines().find_map(|line| {
        let (_, value) = line.split_once(':')?;
        let (width, height) = value.trim().split_once('x')?;
        Some((width.trim().parse().ok()?, height.trim().parse().ok()?))
    })
}

pub fn parse_wm_density(output: &str) -> Option<u32> {
    output
        .lines()
        .find(|line| line.trim_start().starts_with("Physical density:"))
        .or_else(|| output.lines().find(|line| line.contains("density:")))
        .and_then(|line| line.split_once(':'))
        .and_then(|(_, value)| value.trim().parse().ok())
}

pub fn launch_profile_from_display(display: DeviceDisplay) -> LaunchProfile {
    let mut profile = LaunchProfile::default();
    profile.virtual_display.width = display.width;
    profile.virtual_display.height = display.height;
    profile.virtual_display.dpi = display.dpi;
    profile.window.width = Some(display.width);
    profile.window.height = Some(display.height);
    profile
}

pub(crate) fn parse_online_app_metadata_source(
    source: OnlineAppMetadataSource,
    html: &str,
) -> Option<OnlineAppMetadata> {
    let label = parse_online_label(source, html);
    let icon_url = parse_online_icon_url(source, html, label.as_deref());

    if label.is_none() && icon_url.is_none() {
        return None;
    }

    Some(OnlineAppMetadata {
        parser_version: ONLINE_METADATA_PARSER_VERSION,
        source,
        label,
        icon_url,
        icon_cache_path: None,
    })
}

fn cache_package_online_metadata_with_client(
    client: &reqwest::blocking::Client,
    package_name: &str,
    package_dir: &Path,
) -> Option<OnlineAppMetadata> {
    for source in [
        OnlineAppMetadataSource::Meizu,
        OnlineAppMetadataSource::Xiaomi,
        OnlineAppMetadataSource::Myapp,
        OnlineAppMetadataSource::GooglePlay,
    ] {
        let Some(html) = fetch_online_metadata_html(&client, source, package_name) else {
            continue;
        };
        if !online_metadata_page_matches_package(&html, package_name) {
            continue;
        }
        let Some(mut metadata) = parse_online_app_metadata_source(source, &html) else {
            continue;
        };
        if let Some(icon_url) = metadata.icon_url.as_deref() {
            metadata.icon_cache_path = cache_online_icon(&client, package_dir, source, icon_url)
                .map(|path| path.to_string_lossy().to_string());
        }

        if metadata.label.is_some() || metadata.icon_cache_path.is_some() {
            let _ = write_cached_online_metadata(package_dir, &metadata);
            return Some(metadata);
        }
    }

    None
}

fn fetch_online_metadata_html(
    client: &reqwest::blocking::Client,
    source: OnlineAppMetadataSource,
    package_name: &str,
) -> Option<String> {
    let url = online_metadata_url(source, package_name);
    let response = client.get(url).send().ok()?;
    response
        .status()
        .is_success()
        .then_some(response)
        .and_then(|response| response.text().ok())
}

fn online_metadata_url(source: OnlineAppMetadataSource, package_name: &str) -> String {
    match source {
        OnlineAppMetadataSource::Meizu => {
            format!("https://app.meizu.com/apps/public/detail?package_name={package_name}")
        }
        OnlineAppMetadataSource::Xiaomi => {
            format!("https://app.mi.com/details?id={package_name}")
        }
        OnlineAppMetadataSource::Myapp => {
            format!("https://sj.qq.com/appdetail/{package_name}")
        }
        OnlineAppMetadataSource::GooglePlay => {
            format!("https://play.google.com/store/apps/details?id={package_name}&hl=zh-CN")
        }
        OnlineAppMetadataSource::ApkFallback => {
            unreachable!("ApkFallback does not use online metadata URL");
        }
    }
}

fn cache_online_icon(
    client: &reqwest::blocking::Client,
    package_dir: &Path,
    source: OnlineAppMetadataSource,
    icon_url: &str,
) -> Option<PathBuf> {
    let response = client.get(icon_url).send().ok()?;
    if !response.status().is_success() {
        return None;
    }

    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let extension = online_icon_extension(icon_url, content_type);
    let icon_path = package_dir.join(format!("online-icon-{}.{}", source.cache_key(), extension));
    let bytes = response.bytes().ok()?;
    if bytes.is_empty() {
        return None;
    }

    fs::write(&icon_path, bytes).ok()?;
    Some(icon_path)
}

fn online_icon_extension(url: &str, content_type: &str) -> &'static str {
    let lower_type = content_type.to_ascii_lowercase();
    if lower_type.contains("webp") {
        return "webp";
    }
    if lower_type.contains("jpeg") || lower_type.contains("jpg") {
        return "jpg";
    }
    if lower_type.contains("svg") {
        return "svg";
    }

    let lower_url = url.to_ascii_lowercase();
    if lower_url.contains(".webp") {
        "webp"
    } else if lower_url.contains(".jpg") || lower_url.contains(".jpeg") {
        "jpg"
    } else if lower_url.contains(".svg") {
        "svg"
    } else {
        "png"
    }
}

impl OnlineAppMetadataSource {
    fn cache_key(self) -> &'static str {
        match self {
            OnlineAppMetadataSource::Meizu => "meizu",
            OnlineAppMetadataSource::Xiaomi => "xiaomi",
            OnlineAppMetadataSource::Myapp => "myapp",
            OnlineAppMetadataSource::GooglePlay => "google-play",
            OnlineAppMetadataSource::ApkFallback => "apk",
        }
    }
}

fn parse_online_label(source: OnlineAppMetadataSource, html: &str) -> Option<String> {
    let tags: &[&str] = match source {
        OnlineAppMetadataSource::Meizu => &["h3", "h1", "title"],
        OnlineAppMetadataSource::Xiaomi => &["h3", "h1", "title"],
        OnlineAppMetadataSource::Myapp | OnlineAppMetadataSource::GooglePlay => {
            &["h1", "h3", "title"]
        }
        OnlineAppMetadataSource::ApkFallback => &["h1", "h3", "title"],
    };

    let image_candidates = extract_img_candidates(html);
    let icon_hint_offset = image_candidates
        .iter()
        .filter_map(|candidate| {
            let score = online_icon_hint_score(source, candidate);
            (score > 0).then_some((score, candidate.offset))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, offset)| offset);
    let image_alt_labels = image_candidates
        .iter()
        .filter_map(|candidate| candidate.alt.as_deref())
        .filter_map(clean_image_alt_label)
        .collect::<Vec<_>>();

    extract_html_text_candidates(html, tags)
        .into_iter()
        .filter_map(|candidate| {
            let label = clean_online_label(source, &candidate.text)?;
            let score = online_label_score(
                source,
                &candidate,
                &label,
                icon_hint_offset,
                &image_alt_labels,
            );
            (score > 0).then_some((score, label))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, label)| label)
}

fn clean_online_label(source: OnlineAppMetadataSource, value: &str) -> Option<String> {
    let mut label = decode_basic_html_entities(value)
        .replace('\n', " ")
        .replace('\r', " ")
        .trim()
        .to_string();

    if source == OnlineAppMetadataSource::Meizu {
        if let Some((_, value)) = label.rsplit_once('-') {
            label = value.trim().to_string();
        }
    }

    if label.is_empty() || label.contains("应用商店") || label.eq_ignore_ascii_case("google play")
    {
        None
    } else {
        Some(label)
    }
}

fn clean_image_alt_label(value: &str) -> Option<String> {
    let label = decode_basic_html_entities(value)
        .replace("官方新版图标", "")
        .replace("新版图标", "")
        .replace("图标图片", "")
        .replace("图标", "")
        .trim()
        .to_string();

    (!label.is_empty()).then_some(label)
}

fn online_label_score(
    source: OnlineAppMetadataSource,
    candidate: &HtmlTextCandidate,
    label: &str,
    icon_hint_offset: Option<usize>,
    image_alt_labels: &[String],
) -> i32 {
    let mut score = match (source, candidate.tag.as_str()) {
        (OnlineAppMetadataSource::Meizu | OnlineAppMetadataSource::Xiaomi, "h3") => 50,
        (OnlineAppMetadataSource::Myapp | OnlineAppMetadataSource::GooglePlay, "h1") => 50,
        (_, "h1" | "h3") => 30,
        (_, "title") => 8,
        _ => 0,
    };

    if image_alt_labels
        .iter()
        .any(|alt| image_alt_matches_label(alt, label))
    {
        score += 100;
    }

    if let Some(icon_offset) = icon_hint_offset {
        let distance = candidate.offset.abs_diff(icon_offset);
        score += (40 - (distance / 80).min(40)) as i32;
        if candidate.offset > icon_offset {
            score += 20;
        }
    }

    if label.chars().count() > 36 {
        score -= 20;
    }

    score
}

fn parse_online_icon_url(
    source: OnlineAppMetadataSource,
    html: &str,
    label: Option<&str>,
) -> Option<String> {
    extract_img_candidates(html)
        .into_iter()
        .filter_map(|candidate| {
            let score = online_icon_url_score(source, &candidate, label);
            (score > 0).then_some((score, candidate))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, candidate)| candidate.src)
        .and_then(|src| normalize_online_url(&src))
}

fn online_icon_url_score(
    source: OnlineAppMetadataSource,
    candidate: &HtmlImageCandidate,
    label: Option<&str>,
) -> i32 {
    let lower = candidate.src.to_ascii_lowercase();
    let class_name = candidate
        .class_name
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let itemprop = candidate
        .itemprop
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let alt_matches_label = label
        .and_then(|label| {
            candidate
                .alt
                .as_deref()
                .map(|alt| image_alt_matches_label(alt, label))
        })
        .unwrap_or(false);
    let mut score = 0;
    if lower.contains("store-logo")
        || lower.contains("logo-store")
        || lower.contains("default")
        || lower.contains("placeholder")
        || lower.contains("loading")
        || lower.contains("blank")
    {
        return 0;
    }

    match source {
        OnlineAppMetadataSource::Xiaomi if !alt_matches_label => return 0,
        OnlineAppMetadataSource::Meizu
            if !class_name.contains("app_img")
                && !lower.contains("ma_icon")
                && !lower.contains("icon") =>
        {
            return 0
        }
        OnlineAppMetadataSource::Myapp if !alt_matches_label && !lower.contains("ma_icon") => {
            return 0
        }
        OnlineAppMetadataSource::GooglePlay
            if itemprop != "image" && !class_name.contains("t75of") =>
        {
            return 0
        }
        _ => {}
    }

    if alt_matches_label {
        score += 80;
    }
    if class_name.contains("app_img") {
        score += 60;
    }
    if itemprop == "image" {
        score += 60;
    }
    if class_name.contains("gameicon_icon") || class_name.contains("yellow-flower") {
        score += 50;
    }
    if lower.contains("ma_icon") {
        score += 30;
    }
    if lower.contains("icon") {
        score += 16;
    }
    if lower.contains("thumbnail") {
        score += 8;
    }
    match source {
        OnlineAppMetadataSource::Meizu if lower.contains("mzres") || lower.contains("myapp") => {
            score += 2
        }
        OnlineAppMetadataSource::Xiaomi
            if lower.contains("xiaomi") || lower.contains("market.xiaomi.com") =>
        {
            score += 2
        }
        OnlineAppMetadataSource::Myapp if lower.contains("myapp") || lower.contains("qq.com") => {
            score += 2
        }
        OnlineAppMetadataSource::GooglePlay if lower.contains("googleusercontent") => score += 2,
        _ => {}
    }
    score
}

fn online_icon_hint_score(source: OnlineAppMetadataSource, candidate: &HtmlImageCandidate) -> i32 {
    let lower = candidate.src.to_ascii_lowercase();
    let class_name = candidate
        .class_name
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let itemprop = candidate
        .itemprop
        .as_deref()
        .unwrap_or("")
        .to_ascii_lowercase();
    let alt = candidate.alt.as_deref().unwrap_or("");
    let mut score = 0;

    match source {
        OnlineAppMetadataSource::Meizu => {
            if class_name.contains("app_img") {
                score += 100;
            }
            if lower.contains("ma_icon") || lower.contains("icon") {
                score += 30;
            }
        }
        OnlineAppMetadataSource::Xiaomi => {
            if class_name.contains("yellow-flower") {
                score += 100;
            }
            if !clean_image_alt_label(alt).unwrap_or_default().is_empty() {
                score += 60;
            }
            if lower.contains("file.market.xiaomi.com") {
                score += 20;
            }
        }
        OnlineAppMetadataSource::Myapp => {
            if class_name.contains("gameicon_icon") {
                score += 100;
            }
            if lower.contains("ma_icon") {
                score += 80;
            }
        }
        OnlineAppMetadataSource::GooglePlay => {
            if itemprop == "image" {
                score += 100;
            }
            if class_name.contains("t75of") {
                score += 40;
            }
            if lower.contains("googleusercontent") {
                score += 20;
            }
        }
        OnlineAppMetadataSource::ApkFallback => {}
    }
    score
}

fn image_alt_matches_label(alt: &str, label: &str) -> bool {
    let alt = normalize_online_text(&clean_image_alt_label(alt).unwrap_or_else(|| alt.to_string()));
    let label = normalize_online_text(label);

    !alt.is_empty() && !label.is_empty() && (alt.contains(&label) || label.contains(&alt))
}

fn normalize_online_text(value: &str) -> String {
    decode_basic_html_entities(value)
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub(crate) fn online_metadata_page_matches_package(html: &str, package_name: &str) -> bool {
    html.to_ascii_lowercase()
        .contains(&package_name.to_ascii_lowercase())
}

fn extract_html_text_candidates(html: &str, tags: &[&str]) -> Vec<HtmlTextCandidate> {
    let lower_html = html.to_ascii_lowercase();
    let mut candidates = Vec::new();

    for tag in tags {
        let open_marker = format!("<{tag}");
        let close_marker = format!("</{tag}>");
        let mut offset = 0;

        while let Some(relative_start) = lower_html[offset..].find(&open_marker) {
            let open_start = offset + relative_start;
            let Some(relative_open_end) = lower_html[open_start..].find('>') else {
                break;
            };
            let open_end = open_start + relative_open_end + 1;
            let Some(relative_close_start) = lower_html[open_end..].find(&close_marker) else {
                break;
            };
            let close_start = open_end + relative_close_start;
            let text = strip_html_tags(&html[open_end..close_start]);
            if !text.trim().is_empty() {
                candidates.push(HtmlTextCandidate {
                    text: text.trim().to_string(),
                    tag: (*tag).to_string(),
                    offset: open_start,
                });
            }
            offset = close_start + close_marker.len();
        }
    }

    candidates
}

fn extract_img_candidates(html: &str) -> Vec<HtmlImageCandidate> {
    let lower_html = html.to_ascii_lowercase();
    let mut candidates = Vec::new();
    let mut offset = 0;

    while let Some(relative_start) = lower_html[offset..].find("<img") {
        let start = offset + relative_start;
        let Some(relative_end) = lower_html[start..].find('>') else {
            break;
        };
        let end = start + relative_end + 1;
        let tag = &html[start..end];
        if let Some(src) = extract_html_attr(tag, "src") {
            candidates.push(HtmlImageCandidate {
                src,
                alt: extract_html_attr(tag, "alt"),
                class_name: extract_html_attr(tag, "class"),
                itemprop: extract_html_attr(tag, "itemprop"),
                offset: start,
            });
        }
        offset = end;
    }

    candidates
}

fn extract_html_attr(tag: &str, name: &str) -> Option<String> {
    let lower_tag = tag.to_ascii_lowercase();
    let needle = format!("{name}=");
    let start = lower_tag.find(&needle)? + needle.len();
    let quote = tag[start..].chars().next()?;
    if quote == '"' || quote == '\'' {
        let value_start = start + quote.len_utf8();
        let value_end = tag[value_start..].find(quote)? + value_start;
        Some(decode_basic_html_entities(&tag[value_start..value_end]))
    } else {
        let value = tag[start..]
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('>');
        (!value.is_empty()).then(|| decode_basic_html_entities(value))
    }
}

fn normalize_online_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.starts_with("data:") {
        return None;
    }
    if trimmed.starts_with("//") {
        Some(format!("https:{trimmed}"))
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Some(trimmed.to_string())
    } else {
        None
    }
}

fn strip_html_tags(value: &str) -> String {
    let mut output = String::new();
    let mut in_tag = false;
    for ch in value.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => output.push(ch),
            _ => {}
        }
    }
    output
}

fn decode_basic_html_entities(value: &str) -> String {
    decode_numeric_html_entities(value)
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

fn decode_numeric_html_entities(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut rest = value;

    while let Some(start) = rest.find("&#") {
        output.push_str(&rest[..start]);
        let entity_rest = &rest[start + 2..];
        let Some(end) = entity_rest.find(';') else {
            output.push_str(&rest[start..]);
            return output;
        };
        let entity = &entity_rest[..end];
        let codepoint = entity
            .strip_prefix(['x', 'X'])
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .or_else(|| entity.parse::<u32>().ok());

        if let Some(ch) = codepoint.and_then(char::from_u32) {
            output.push(ch);
        } else {
            output.push_str(&rest[start..start + 2 + end + 1]);
        }
        rest = &entity_rest[end + 1..];
    }

    output.push_str(rest);
    output
}

fn package_metadata_dir(cache_dir: &Path, _serial: &str, package_name: &str) -> PathBuf {
    cache_dir.join(sanitize_path_segment(package_name))
}

pub(crate) fn read_cached_online_metadata(package_dir: &Path) -> Option<OnlineAppMetadata> {
    let data = fs::read_to_string(package_dir.join("online-metadata.json")).ok()?;
    let mut metadata: OnlineAppMetadata = serde_json::from_str(&data).ok()?;
    if metadata.parser_version != ONLINE_METADATA_PARSER_VERSION {
        return None;
    }
    if metadata
        .icon_cache_path
        .as_ref()
        .map(|path| !Path::new(path).exists())
        .unwrap_or(false)
    {
        metadata.icon_cache_path = None;
    }
    Some(metadata)
}

pub(crate) fn write_cached_online_metadata(
    package_dir: &Path,
    metadata: &OnlineAppMetadata,
) -> AppResult<()> {
    fs::create_dir_all(package_dir)?;
    let data = serde_json::to_string_pretty(metadata)?;
    fs::write(package_dir.join("online-metadata.json"), data)?;
    Ok(())
}

fn sanitize_path_segment(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => ch,
        })
        .collect()
}

pub(crate) fn parse_adaptive_icon_drawable_refs(xmltree: &str) -> Option<AdaptiveIconDrawableRefs> {
    if !xmltree.contains("E: adaptive-icon") {
        return None;
    }

    let mut current_layer: Option<&str> = None;
    let mut refs = AdaptiveIconDrawableRefs {
        background: None,
        foreground: None,
    };

    for line in xmltree.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("E: background") {
            current_layer = Some("background");
            continue;
        }
        if trimmed.starts_with("E: foreground") {
            current_layer = Some("foreground");
            continue;
        }
        if trimmed.starts_with("E: monochrome") || trimmed.starts_with("E: ") {
            current_layer = None;
            continue;
        }

        if !trimmed.contains("android:drawable") {
            continue;
        }
        let Some(resource_id) = parse_resource_ref_from_xmltree_attr(trimmed) else {
            continue;
        };
        match current_layer {
            Some("background") => refs.background = Some(resource_id),
            Some("foreground") => refs.foreground = Some(resource_id),
            _ => {}
        }
    }

    if refs.background.is_some() || refs.foreground.is_some() {
        Some(refs)
    } else {
        None
    }
}

fn parse_drawable_or_src_ref(xmltree: &str) -> Option<String> {
    xmltree.lines().find_map(|line| {
        let trimmed = line.trim();
        if trimmed.contains("android:drawable") || trimmed.contains("android:src") {
            parse_resource_ref_from_xmltree_attr(trimmed)
        } else {
            None
        }
    })
}

fn parse_resource_ref_from_xmltree_attr(line: &str) -> Option<String> {
    let marker = "=@";
    let start = line.find(marker)? + marker.len();
    let rest = &line[start..];
    let end = rest
        .find(|ch: char| ch.is_whitespace() || ch == ')' || ch == ',')
        .unwrap_or(rest.len());
    let value = rest[..end].trim();
    if value.starts_with("0x") {
        Some(value.to_ascii_lowercase())
    } else {
        None
    }
}

#[cfg(test)]
pub(crate) fn resolve_resource_file_path(resources: &str, resource_id: &str) -> Option<String> {
    resolve_apk_resource_value(resources, resource_id).and_then(|value| value.file_path)
}

fn resolve_apk_resource_value(resources: &str, resource_id: &str) -> Option<ApkResourceValue> {
    let resource_id = resource_id.to_ascii_lowercase();
    let mut in_resource = false;
    let mut file_candidates: Vec<(u32, String)> = Vec::new();
    let mut color: Option<String> = None;

    for line in resources.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("resource 0x") {
            if in_resource {
                break;
            }
            in_resource = trimmed
                .to_ascii_lowercase()
                .starts_with(&format!("resource {resource_id} "));
            continue;
        }
        if !in_resource {
            continue;
        }

        if let Some(path) = parse_resource_file_line(trimmed) {
            file_candidates.push((resource_density_score(trimmed), path));
            continue;
        }
        if color.is_none() {
            color = parse_resource_color_line(trimmed);
        }
    }

    file_candidates.sort_by(|a, b| b.0.cmp(&a.0));
    let file_path = file_candidates.into_iter().next().map(|(_, path)| path);
    if file_path.is_some() || color.is_some() {
        Some(ApkResourceValue { file_path, color })
    } else {
        None
    }
}

fn parse_resource_file_line(line: &str) -> Option<String> {
    let marker = "(file) ";
    let start = line.find(marker)? + marker.len();
    let rest = &line[start..];
    let end = rest.find(" type=").unwrap_or(rest.len());
    let path = rest[..end].trim();
    if path.starts_with("res/") {
        Some(path.to_string())
    } else {
        None
    }
}

fn parse_resource_color_line(line: &str) -> Option<String> {
    let value = line.split_whitespace().find(|part| {
        part.starts_with('#')
            && (part.len() == 7 || part.len() == 9)
            && part[1..].chars().all(|ch| ch.is_ascii_hexdigit())
    })?;
    Some(value.to_string())
}

fn resource_density_score(line: &str) -> u32 {
    let Some(start) = line.find('(') else {
        return 0;
    };
    let Some(end) = line[start + 1..].find(')') else {
        return 0;
    };
    let qualifiers = &line[start + 1..start + 1 + end];
    if qualifiers.is_empty() {
        return 0;
    }
    if qualifiers.contains("xxxhdpi") {
        return 640;
    }
    if qualifiers.contains("xxhdpi") {
        return 480;
    }
    if qualifiers.contains("xhdpi") {
        return 320;
    }
    if qualifiers.contains("hdpi") {
        return 240;
    }
    if qualifiers.contains("mdpi") {
        return 160;
    }
    if qualifiers.contains("ldpi") {
        return 120;
    }
    1
}

fn is_image_resource_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".png")
        || lower.ends_with(".webp")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
}

fn image_extension(path: &str) -> &'static str {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".webp") {
        "webp"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "jpg"
    } else {
        "png"
    }
}

pub(crate) fn apk_icon_cache_file_name(extension: &str, force_unique: bool) -> String {
    if force_unique {
        format!("online-icon-apk-{}.{}", uuid::Uuid::new_v4(), extension)
    } else {
        format!("online-icon-apk.{extension}")
    }
}

fn aapt2_path_from_aapt(aapt_path: &str) -> PathBuf {
    let mut path = PathBuf::from(aapt_path);
    path.set_file_name(if cfg!(windows) { "aapt2.exe" } else { "aapt2" });
    path
}

fn extract_apk_file(apk_path: &Path, output_dir: &Path, file_path: &str) -> Option<PathBuf> {
    let extracted = output_dir.join(file_path.trim_start_matches('/'));
    if extracted.exists() {
        return Some(extracted);
    }
    let status = hidden_command("tar.exe")
        .args(["-xf", &apk_path.to_string_lossy(), "-C"])
        .arg(output_dir)
        .arg(file_path.trim_start_matches('/'))
        .output()
        .ok()?;
    if status.status.success() && extracted.exists() {
        Some(extracted)
    } else {
        None
    }
}

fn resolve_adaptive_icon_layer(
    aapt_path: &str,
    apk_path: &Path,
    resources: &str,
    resource_id: &str,
    depth: u8,
) -> Option<AdaptiveIconLayer> {
    if depth > 3 {
        return None;
    }
    let value = resolve_apk_resource_value(resources, resource_id)?;
    if let Some(path) = value.file_path {
        if is_image_resource_path(&path) {
            return Some(AdaptiveIconLayer::File(path));
        }
        if path.to_ascii_lowercase().ends_with(".xml") {
            let xmltree_output = hidden_command(aapt_path)
                .arg("dump")
                .arg("xmltree")
                .arg(apk_path)
                .arg(&path)
                .output()
                .ok()?;
            if !xmltree_output.status.success() {
                return None;
            }
            let xmltree = String::from_utf8_lossy(&xmltree_output.stdout);
            let nested_id = parse_drawable_or_src_ref(&xmltree)?;
            return resolve_adaptive_icon_layer(
                aapt_path,
                apk_path,
                resources,
                &nested_id,
                depth + 1,
            );
        }
    }
    value.color.map(AdaptiveIconLayer::Color)
}

fn compose_adaptive_icon_png(
    background: Option<&Path>,
    background_color: Option<&str>,
    foreground: &Path,
    target_icon: &Path,
) -> Option<PathBuf> {
    if target_icon.exists() {
        return Some(target_icon.to_path_buf());
    }

    let foreground_image = image::open(foreground).ok()?.to_rgba8();
    let mut composed = if let Some(background) = background {
        let mut background_image = image::open(background).ok()?.to_rgba8();
        if background_image.dimensions() != foreground_image.dimensions() {
            background_image = image::imageops::resize(
                &background_image,
                foreground_image.width(),
                foreground_image.height(),
                image::imageops::FilterType::Lanczos3,
            );
        }
        background_image
    } else {
        let color = parse_android_color(background_color.unwrap_or("#00000000"))?;
        image::RgbaImage::from_pixel(
            foreground_image.width(),
            foreground_image.height(),
            image::Rgba(color),
        )
    };

    image::imageops::overlay(&mut composed, &foreground_image, 0, 0);
    composed.save(target_icon).ok()?;
    Some(target_icon.to_path_buf())
}

fn parse_android_color(value: &str) -> Option<[u8; 4]> {
    let hex = value.strip_prefix('#')?;
    let parse = |range: std::ops::Range<usize>| u8::from_str_radix(&hex[range], 16).ok();
    match hex.len() {
        6 => Some([parse(0..2)?, parse(2..4)?, parse(4..6)?, 0xff]),
        8 => Some([parse(2..4)?, parse(4..6)?, parse(6..8)?, parse(0..2)?]),
        _ => None,
    }
}

fn cache_adaptive_icon_from_apk(
    aapt_path: &str,
    apk_path: &Path,
    package_dir: &Path,
    icon_path: &str,
    force_unique: bool,
) -> Option<PathBuf> {
    let target_icon = package_dir.join(apk_icon_cache_file_name("png", force_unique));
    if target_icon.exists() {
        return Some(target_icon);
    }

    let xmltree_output = hidden_command(aapt_path)
        .arg("dump")
        .arg("xmltree")
        .arg(apk_path)
        .arg(icon_path)
        .output()
        .ok()?;
    if !xmltree_output.status.success() {
        return None;
    }
    let xmltree = String::from_utf8_lossy(&xmltree_output.stdout);
    let refs = parse_adaptive_icon_drawable_refs(&xmltree)?;
    let foreground_id = refs.foreground?;

    let aapt2_path = aapt2_path_from_aapt(aapt_path);
    let aapt2_path_text = aapt2_path.to_string_lossy();
    let resources_output = hidden_command(&aapt2_path_text)
        .arg("dump")
        .arg("resources")
        .arg(apk_path)
        .output()
        .ok()?;
    if !resources_output.status.success() {
        return None;
    }
    let resources = String::from_utf8_lossy(&resources_output.stdout);

    let foreground_layer =
        resolve_adaptive_icon_layer(aapt_path, apk_path, &resources, &foreground_id, 0)?;
    let AdaptiveIconLayer::File(foreground_file) = foreground_layer else {
        return None;
    };
    let foreground_path = extract_apk_file(apk_path, package_dir, &foreground_file)?;

    let background_layer = refs
        .background
        .as_deref()
        .and_then(|id| resolve_adaptive_icon_layer(aapt_path, apk_path, &resources, id, 0));
    let (background_path, background_color) = match background_layer {
        Some(AdaptiveIconLayer::File(path)) => {
            (extract_apk_file(apk_path, package_dir, &path), None)
        }
        Some(AdaptiveIconLayer::Color(color)) => (None, Some(color)),
        None => (None, Some("#00000000".to_string())),
    };

    compose_adaptive_icon_png(
        background_path.as_deref(),
        background_color.as_deref(),
        &foreground_path,
        &target_icon,
    )
}

fn cache_image_icon_from_apk(
    apk_path: &Path,
    package_dir: &Path,
    icon_path: &str,
    force_unique: bool,
) -> Option<PathBuf> {
    if !is_image_resource_path(icon_path) {
        return None;
    }
    let target_icon = package_dir.join(apk_icon_cache_file_name(
        image_extension(icon_path),
        force_unique,
    ));
    if target_icon.exists() {
        return Some(target_icon);
    }
    let extracted = extract_apk_file(apk_path, package_dir, icon_path)?;
    fs::rename(&extracted, &target_icon).ok()?;
    Some(target_icon)
}

/// Remove legacy per-device-per-package metadata directories created by the
/// old `package_metadata_dir` which nested under device serial. Now that
/// metadata is stored flat (under package name only), these directories are
/// stale. Called on each scan so the cleanup eventually covers every device.
fn cleanup_legacy_device_metadata_dirs(cache_dir: &Path, serial: &str, apps: &[AppEntry]) {
    let sanitized_serial = sanitize_path_segment(serial);
    for app in apps {
        let legacy_dir = cache_dir
            .join(&sanitized_serial)
            .join(sanitize_path_segment(&app.package_name));
        if legacy_dir.exists() {
            let _ = fs::remove_dir_all(&legacy_dir);
        }
    }
    // Also try to remove the empty device directory
    let device_dir = cache_dir.join(&sanitized_serial);
    if let Ok(mut entries) = fs::read_dir(&device_dir) {
        if entries.next().is_none() {
            let _ = fs::remove_dir(&device_dir);
        }
    }
}

/// Fallback: extract app label and icon from the installed APK using aapt.
/// Pulls the APK from device, runs aapt dump badging to get the label, then
/// uses aapt dump xmltree + aapt2 to resolve and render the icon.
fn cache_package_apk_metadata(
    adb_path: &str,
    aapt_path: &str,
    serial: &str,
    package_name: &str,
    package_dir: &Path,
    force_unique_icon: bool,
) -> Option<OnlineAppMetadata> {
    fs::create_dir_all(package_dir).ok()?;

    // 1. adb shell pm path <package> to get the APK path on device
    let pm_output = hidden_command(adb_path)
        .args(["-s", serial, "shell", "pm", "path", package_name])
        .output()
        .ok()?;
    if !pm_output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&pm_output.stdout);
    let remote_apk = stdout
        .lines()
        .find_map(|line| line.strip_prefix("package:").map(|s| s.trim()))?;

    // 2. adb pull to cache it locally
    let apk_path = package_dir.join("base.apk");
    if !apk_path.exists() {
        let pull_status = hidden_command(adb_path)
            .args(["-s", serial, "pull", remote_apk])
            .arg(&apk_path)
            .output()
            .ok()?;
        if !pull_status.status.success() {
            return None;
        }
    }

    // 3. aapt dump badging to get label
    let badging_output = hidden_command(aapt_path)
        .arg("dump")
        .arg("badging")
        .arg(&apk_path)
        .output()
        .ok()?;
    if !badging_output.status.success() {
        let _ = fs::remove_file(&apk_path);
        return None;
    }
    let badging_text = String::from_utf8_lossy(&badging_output.stdout);

    let label = badging_text
        .lines()
        .find_map(|line| {
            let trimmed = line.trim();
            if !trimmed.starts_with("application:") && !trimmed.starts_with("application-label:") {
                return None;
            }
            // Parse: application-label:'WeChat'
            if let Some(value) = trimmed.strip_prefix("application-label:'") {
                return value.strip_suffix('\'').map(|s| s.to_string());
            }
            // Parse: application: label='WeChat' icon=...
            for part in trimmed.split_whitespace() {
                if let Some(value) = part.strip_prefix("label='") {
                    return value.strip_suffix('\'').map(|s| s.to_string());
                }
            }
            None
        })
        .or_else(|| {
            // Also try the simpler application-label line
            badging_text.lines().find_map(|line| {
                let trimmed = line.trim();
                if trimmed.starts_with("application-label:'") {
                    let rest = trimmed.strip_prefix("application-label:'")?;
                    rest.strip_suffix('\'').map(|s| s.to_string())
                } else {
                    None
                }
            })
        });

    // 4. Extract icon from APK using aapt dump badging icon path.
    //    Adaptive icons put an .xml on the "application:" line and PNGs on
    //    "application-icon-<density>:" lines. Prefer the highest-density PNG,
    //    then non-XML from application:, then fall back to any icon path.
    let icon_path_in_apk: Option<String> = {
        let mut icon_candidates: Vec<(u32, String)> = Vec::new();
        for line in badging_text.lines() {
            let trimmed = line.trim();
            let (density, path): (u32, Option<&str>) =
                if let Some(rest) = trimmed.strip_prefix("application-icon-") {
                    // application-icon-160:'res/mimap-mdpi-v4/ic_launcher.png'
                    let (density_str, path_part) = rest.split_once(':')?;
                    let density = density_str.parse::<u32>().ok().unwrap_or(0);
                    let path = path_part.trim_matches('\'');
                    (density, Some(path))
                } else if trimmed.starts_with("application:") {
                    // application: label='App' icon='res/mimap-xxxhdpi/ic_launcher.png'
                    let path = trimmed
                        .split_whitespace()
                        .find_map(|part| part.strip_prefix("icon='")?.strip_suffix('\''));
                    (0, path)
                } else {
                    continue;
                };
            if let Some(path) = path {
                icon_candidates.push((density, path.to_string()));
            }
        }
        if icon_candidates.is_empty() {
            None
        } else {
            // Prefer highest density, and prefer PNG over XML at the same density
            icon_candidates.sort_by(|a, b| {
                let a_is_xml = a.1.ends_with(".xml");
                let b_is_xml = b.1.ends_with(".xml");
                b.0.cmp(&a.0).then_with(|| a_is_xml.cmp(&b_is_xml))
            });
            Some(icon_candidates[0].1.clone())
        }
    };

    let icon_cache_path = icon_path_in_apk.and_then(|icon_path| {
        let cached_icon = if icon_path.to_ascii_lowercase().ends_with(".xml") {
            cache_adaptive_icon_from_apk(
                aapt_path,
                &apk_path,
                package_dir,
                &icon_path,
                force_unique_icon,
            )
        } else {
            cache_image_icon_from_apk(&apk_path, package_dir, &icon_path, force_unique_icon)
        }?;
        Some(cached_icon.to_string_lossy().to_string())
    });

    let metadata = OnlineAppMetadata {
        parser_version: ONLINE_METADATA_PARSER_VERSION,
        source: OnlineAppMetadataSource::ApkFallback,
        label: label.clone(),
        icon_url: None,
        icon_cache_path: icon_cache_path.clone(),
    };

    if metadata.label.is_some() || metadata.icon_cache_path.is_some() {
        let _ = write_cached_online_metadata(package_dir, &metadata);
        Some(metadata)
    } else {
        None
    }
}

fn push_notification(
    device_serial: &str,
    notifications: &mut Vec<AdbNotification>,
    package_name: Option<String>,
    title: Option<String>,
    text: Option<String>,
) {
    if text
        .as_deref()
        .map(|value| value.trim().is_empty())
        .unwrap_or(true)
    {
        return;
    }

    let body = [title, text]
        .into_iter()
        .flatten()
        .filter(|value| !value.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");

    if body.trim().is_empty() {
        return;
    }

    notifications.push(AdbNotification {
        device_serial: device_serial.to_string(),
        app_label: package_name,
        body,
    });
}

fn extract_notification_pkg(line: &str) -> Option<String> {
    line.split_whitespace()
        .find_map(|part| part.strip_prefix("pkg="))
        .map(|value| value.trim_end_matches(',').to_string())
        .filter(|value| !value.is_empty())
}

fn clean_notification_value(value: &str) -> Option<String> {
    let mut cleaned = value
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string();

    for wrapper in ["SpannableString", "String"] {
        let prefix = format!("{wrapper} (");
        if cleaned.starts_with(&prefix) && cleaned.ends_with(')') {
            cleaned = cleaned[prefix.len()..cleaned.len() - 1].trim().to_string();
            break;
        }
    }

    if cleaned.is_empty()
        || cleaned.eq_ignore_ascii_case("null")
        || cleaned.eq_ignore_ascii_case("<redacted>")
    {
        None
    } else {
        Some(cleaned)
    }
}
