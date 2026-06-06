use crate::error::{AppError, AppResult};
use crate::models::{AppEntry, DeviceDisplay, DeviceInfo, DeviceState, LaunchProfile};
use std::process::Command;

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

        let mut devices = parse_adb_devices(
            &String::from_utf8_lossy(&output.stdout),
            default_serial,
        );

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
            .args(["-s", serial, "shell", "dumpsys", "notification", "--noredact"])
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
    output
        .lines()
        .filter_map(|line| {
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
                is_default: default_serial == Some(serial.as_str()),
                serial,
                model: None,
                manufacturer: None,
                display: None,
                state,
            })
        })
        .collect()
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
            let label = package_name
                .rsplit('.')
                .next()
                .filter(|name| !name.is_empty())
                .unwrap_or(package_name)
                .to_string();

            Some(AppEntry {
                device_serial: device_serial.to_string(),
                label,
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
    let fallback_label = package_name
        .rsplit('.')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(&package_name)
        .to_string();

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
    profile.window.width = Some(((display.width as f32) * 0.4).round() as u32);
    profile.window.height = Some(((display.height as f32) * 0.4).round() as u32);
    profile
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
    let cleaned = value
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string();

    if cleaned.is_empty()
        || cleaned.eq_ignore_ascii_case("null")
        || cleaned.eq_ignore_ascii_case("<redacted>")
    {
        None
    } else {
        Some(cleaned)
    }
}
