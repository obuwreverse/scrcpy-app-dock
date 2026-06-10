use crate::error::{AppError, AppResult};
use crate::models::{AppEntry, DeviceDisplay, DeviceInfo, DeviceState, LaunchProfile};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::sync::Mutex;

pub struct AdbAdapter {
    adb_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbNotification {
    pub device_serial: String,
    pub app_label: Option<String>,
    pub body: String,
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

    /// Enrich apps with labels and icons using the on-device bridge.
    /// Icon cache: {cache_dir}/{package_name}.png
    pub fn enrich_apps_with_bridge(
        &self,
        serial: &str,
        apps: &mut [AppEntry],
        cache_dir: &Path,
    ) {
        let packages_needing_bridge: Vec<String> = {
            let mut seen = std::collections::BTreeSet::new();
            apps.iter()
                .map(|app| app.package_name.clone())
                .filter(|name| seen.insert(name.clone()))
                .filter(|name| {
                    // Need bridge if no icon cached on disk
                    !bridge_icon_path(cache_dir, name).exists()
                })
                .collect()
        };

        let total_unique: usize = apps.iter()
            .map(|a| &a.package_name)
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        let cached_count = total_unique - packages_needing_bridge.len();
        eprintln!(
            "[bridge] {}/{} unique packages need metadata, {cached_count} cached",
            packages_needing_bridge.len(),
            total_unique,
        );

        if packages_needing_bridge.is_empty() {
            return;
        }

        if !ensure_bridge_installed(&self.adb_path, serial) {
            eprintln!("[bridge] cannot install bridge APK — skipping enrichment");
            return;
        }

        let adb_path = &self.adb_path;
        let total = packages_needing_bridge.len();

        // Process in batches of 5
        use std::sync::Arc;
        let results = Arc::new(Mutex::new(Vec::new()));
        for chunk in packages_needing_bridge.chunks(5) {
            let results = Arc::clone(&results);
            std::thread::scope(|scope| {
                for package_name in chunk {
                    let cache_dir = cache_dir.to_path_buf();
                    let adb_path = adb_path.clone();
                    let serial = serial.to_string();
                    let pkg = package_name.clone();
                    let results = Arc::clone(&results);
                    scope.spawn(move || {
                        let label = bridge_fetch_label_and_icon(
                            &adb_path, &serial, &pkg, &cache_dir,
                        );
                        results.lock().unwrap().push((pkg, label));
                    });
                }
            });
        }

        let results = Arc::try_unwrap(results).unwrap_or_else(|_| unreachable!()).into_inner().unwrap();
        for (pkg, label) in results {
            for app in apps.iter_mut() {
                if app.package_name == pkg {
                    if let Some(ref label) = label {
                        app.label = label.clone();
                    }
                    let icon_path = bridge_icon_path(cache_dir, &pkg);
                    if icon_path.exists() {
                        app.icon_cache_path = Some(icon_path.to_string_lossy().to_string());
                    }
                    break;
                }
            }
        }

        let fetched = packages_needing_bridge.iter()
            .filter(|name| bridge_icon_path(cache_dir, name).exists())
            .count();
        eprintln!("[bridge] done: {fetched}/{total} icons fetched");
        if fetched == 0 && total > 0 {
            eprintln!("[bridge] 0 icons — check device is unlocked and allows unknown sources");
        }
    }

    pub fn refresh_app_bridge(
        &self,
        serial: &str,
        app: &AppEntry,
        cache_dir: &Path,
    ) -> AppEntry {
        let mut refreshed = app.clone();
        let label = bridge_fetch_label_and_icon(
            &self.adb_path, serial, &app.package_name, cache_dir,
        );
        if let Some(label) = label {
            refreshed.label = label;
        }
        let icon_path = bridge_icon_path(cache_dir, &app.package_name);
        if icon_path.exists() {
            refreshed.icon_cache_path = Some(icon_path.to_string_lossy().to_string());
        }
        refreshed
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
        eprintln!(
            "[adb] device serial={} identity={} existing_identities={:?}",
            device.serial,
            identity,
            devices.iter().map(|d: &DeviceInfo| canonical_adb_device_identity(&d.serial)).collect::<Vec<_>>()
        );
        if let Some(index) = devices.iter().position(|existing: &DeviceInfo| {
            canonical_adb_device_identity(&existing.serial) == identity
        }) {
            let keep = prefer_adb_device(&device, &devices[index]);
            eprintln!(
                "[adb]   duplicate identity — prefer={keep} existing_serial={}",
                devices[index].serial
            );
            if keep {
                devices[index] = device;
            } else if device.is_default {
                devices[index].is_default = true;
            }
        } else {
            eprintln!("[adb]   new identity — adding");
            devices.push(device);
        }
    }

    devices
}

pub(crate) fn canonical_adb_device_identity(serial: &str) -> String {
    let Some(rest) = serial.strip_prefix("adb-") else {
        return serial.to_string();
    };
    // Strip the mDNS TLS suffix if present, then extract the hardware
    // serial from before the last '-' (the connection-specific suffix).
    let base = match rest.split_once("._adb-tls-connect._tcp") {
        Some((prefix, _)) => prefix,
        None => rest,
    };
    base.rsplit_once('-')
        .map(|(hardware_serial, _)| hardware_serial)
        .unwrap_or(base)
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
                canonical_serial: device_serial.to_string(),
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
        canonical_serial: device_serial.to_string(),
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

// ── Bridge icon cache ───────────────────────────────────────────────────────

/// Icon cache location: {cache_dir}/{package_name}.png
pub(crate) fn bridge_icon_path(cache_dir: &Path, package_name: &str) -> PathBuf {
    cache_dir.join(format!("{package_name}.png"))
}

// ── On-device bridge (ContentProvider) ──────────────────────────────────────

const BRIDGE_PACKAGE: &str = "com.scrcpyappdock.bridge";
const BRIDGE_AUTHORITY: &str = "com.scrcpyappdock.bridge";

static BRIDGE_INSTALL_FAILED: AtomicBool = AtomicBool::new(false);
static BRIDGE_VERSION_LOGGED: AtomicBool = AtomicBool::new(false);

fn ensure_bridge_installed(adb_path: &str, serial: &str) -> bool {
    if BRIDGE_INSTALL_FAILED.load(Ordering::Relaxed) {
        return false;
    }
    let check = match hidden_command(adb_path)
        .args(["-s", serial, "shell", "pm", "list", "packages", BRIDGE_PACKAGE])
        .output()
    {
        Ok(o) if o.status.success() => o,
        Err(e) => {
            eprintln!("[bridge] adb pm list packages failed: {e}");
            return false;
        }
        Ok(o) => {
            eprintln!(
                "[bridge] adb pm list packages exited {}: {}",
                o.status,
                String::from_utf8_lossy(&o.stderr).trim()
            );
            return false;
        }
    };
    if String::from_utf8_lossy(&check.stdout).contains(BRIDGE_PACKAGE) {
        let expected_version = "3";
        let version_ok = hidden_command(adb_path)
            .args(["-s", serial, "shell", "dumpsys", "package", BRIDGE_PACKAGE])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .map(|s| s.contains(&format!("versionName={expected_version}")))
            .unwrap_or(false);
        if version_ok {
            if !BRIDGE_VERSION_LOGGED.swap(true, Ordering::Relaxed) {
                eprintln!("[bridge] already installed (v{expected_version})");
            }
            return true;
        }
        eprintln!("[bridge] outdated version, reinstalling...");
        let _ = hidden_command(adb_path)
            .args(["-s", serial, "uninstall", BRIDGE_PACKAGE])
            .output();
    }
    eprintln!("[bridge] not installed, installing helper.apk ({serial})...");
    let apk_bytes = include_bytes!("../../helper.apk");
    let tmp = std::env::temp_dir().join("scrcpy_bridge.apk");
    if let Err(e) = fs::write(&tmp, apk_bytes) {
        eprintln!("[bridge] failed to write temp apk: {e}");
        return false;
    }
    let install = match hidden_command(adb_path)
        .args(["-s", serial, "install", &tmp.to_string_lossy()])
        .output()
    {
        Ok(o) => {
            eprintln!(
                "[bridge] adb install exit={} stdout={} stderr={}",
                o.status,
                String::from_utf8_lossy(&o.stdout).trim(),
                String::from_utf8_lossy(&o.stderr).trim(),
            );
            o
        }
        Err(e) => {
            BRIDGE_INSTALL_FAILED.store(true, Ordering::Relaxed);
            eprintln!("[bridge] adb install spawn failed: {e}");
            let _ = fs::remove_file(&tmp);
            return false;
        }
    };
    let _ = fs::remove_file(&tmp);
    if !install.status.success() {
        let stderr = String::from_utf8_lossy(&install.stderr);
        if stderr.contains("already being installed") {
            eprintln!("[bridge] another install in progress, waiting...");
            std::thread::sleep(Duration::from_secs(3));
            if let Ok(o) = hidden_command(adb_path)
                .args(["-s", serial, "shell", "pm", "list", "packages", BRIDGE_PACKAGE])
                .output()
            {
                if o.status.success()
                    && String::from_utf8_lossy(&o.stdout).contains(BRIDGE_PACKAGE)
                {
                    eprintln!("[bridge] installed by other process, continuing");
                    return true;
                }
            }
        }
        if !stderr.contains("already being installed") {
            BRIDGE_INSTALL_FAILED.store(true, Ordering::Relaxed);
        }
        eprintln!("[bridge] INSTALL FAILED — check device is unlocked and allows unknown sources");
        return false;
    }
    eprintln!("[bridge] installed successfully");
    true
}

/// Query the bridge for label + base64 icon, decode PNG to cache dir.
/// Returns the label if successful (icon is written to {cache_dir}/{pkg}.png).
fn bridge_fetch_label_and_icon(
    adb_path: &str, serial: &str, package_name: &str, cache_dir: &Path,
) -> Option<String> {
    let uri = format!("content://{}/{}", BRIDGE_AUTHORITY, package_name);
    let label_out = hidden_command(adb_path)
        .args(["-s", serial, "shell", "content", "query", "--uri", &uri, "--projection", "label"])
        .output().ok()?;
    if !label_out.status.success() { return None; }
    let label = parse_cursor_column(&String::from_utf8_lossy(&label_out.stdout), "label")?;

    let icon_out = hidden_command(adb_path)
        .args(["-s", serial, "shell", "content", "query", "--uri", &uri, "--projection", "icon_png"])
        .output().ok()?;
    if icon_out.status.success() {
        if let Some(b64) = parse_cursor_column(&String::from_utf8_lossy(&icon_out.stdout), "icon_png")
        {
            use base64::Engine;
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&b64) {
                let target = bridge_icon_path(cache_dir, package_name);
                let _ = fs::create_dir_all(cache_dir);
                let _ = fs::write(&target, &bytes);
            }
        }
    }

    Some(label)
}

fn parse_cursor_column(stdout: &str, column: &str) -> Option<String> {
    let prefix = format!("{}=", column);
    stdout.lines().find_map(|line| {
        let t = line.trim();
        if !t.starts_with("Row:") { return None; }
        t.find(&prefix).map(|i| {
            let raw = &t[i + prefix.len()..];
            let value = raw.split(',').next().unwrap_or(raw).trim();
            value.to_string()
        })
    }).filter(|v| !v.is_empty())
}

// ── Notification helpers ────────────────────────────────────────────────────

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