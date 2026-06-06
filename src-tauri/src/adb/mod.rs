use crate::error::{AppError, AppResult};
use crate::models::{AppEntry, DeviceInfo, DeviceState, LaunchProfile};
use std::process::Command;

pub struct AdbAdapter {
    adb_path: String,
}

impl AdbAdapter {
    pub fn new(adb_path: String) -> Self {
        Self { adb_path }
    }

    pub fn check(&self) -> AppResult<String> {
        let output = Command::new(&self.adb_path).arg("version").output()?;
        if !output.status.success() {
            return Err(AppError::Message(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub fn list_devices(&self, default_serial: Option<&str>) -> AppResult<Vec<DeviceInfo>> {
        let output = Command::new(&self.adb_path).arg("devices").output()?;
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
        }

        Ok(devices)
    }

    pub fn scan_apps(&self, serial: &str) -> AppResult<Vec<AppEntry>> {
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

        let primary = Command::new(&self.adb_path).args(primary_args).output()?;

        if primary.status.success() {
            let apps = parse_launcher_activities(serial, &String::from_utf8_lossy(&primary.stdout));
            if !apps.is_empty() {
                return Ok(apps);
            }
        }

        let fallback = Command::new(&self.adb_path).args(fallback_args).output()?;
        if !fallback.status.success() {
            return Err(AppError::Message(
                String::from_utf8_lossy(&fallback.stderr).to_string(),
            ));
        }

        Ok(parse_launcher_activities(
            serial,
            &String::from_utf8_lossy(&fallback.stdout),
        ))
    }

    pub fn reverse_tcp(&self, serial: &str, port: u16) -> AppResult<()> {
        let endpoint = format!("tcp:{port}");
        let output = Command::new(&self.adb_path)
            .args(["-s", serial, "reverse", &endpoint, &endpoint])
            .output()?;

        if !output.status.success() {
            return Err(AppError::Message(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        Ok(())
    }

    fn read_prop(&self, serial: &str, prop: &str) -> Option<String> {
        let output = Command::new(&self.adb_path)
            .args(["-s", serial, "shell", "getprop", prop])
            .output()
            .ok()?;

        if !output.status.success() {
            return None;
        }

        let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
        (!value.is_empty()).then_some(value)
    }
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
                state,
            })
        })
        .collect()
}

pub fn parse_launcher_activities(device_serial: &str, output: &str) -> Vec<AppEntry> {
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
