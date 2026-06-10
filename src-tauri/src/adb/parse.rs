use crate::models::{AppEntry, DeviceDisplay, DeviceInfo, DeviceState, LaunchProfile};

/// Parse `adb devices` output into a deduplicated device list.
/// Duplicate identities (same physical device via USB + wireless) are merged,
/// preferring the higher-ranked connection.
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

/// Extract the canonical hardware identity from an ADB serial.
///
/// USB serials (e.g. `SERIAL_A`) map to themselves.
/// Wireless mDNS serials (e.g. `adb-SERIAL_A-...`) strip the mDNS TLS
/// suffix (if present) and the connection-specific port suffix to recover
/// the hardware serial.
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

// ── Launcher activity parsing ───────────────────────────────────────────────

/// Parse `cmd package query-activities` or `pm query-intent-activities` output
/// into a list of launchable apps.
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

pub(crate) fn with_launch_profile(mut apps: Vec<AppEntry>, profile: LaunchProfile) -> Vec<AppEntry> {
    for app in &mut apps {
        app.launch_defaults = profile.clone();
    }
    apps
}

// ── Display helpers ─────────────────────────────────────────────────────────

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
