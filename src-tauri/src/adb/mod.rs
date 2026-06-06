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

        Ok(parse_adb_devices(
            &String::from_utf8_lossy(&output.stdout),
            default_serial,
        ))
    }

    pub fn scan_apps(&self, serial: &str) -> AppResult<Vec<AppEntry>> {
        let output = Command::new(&self.adb_path)
            .args([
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
            ])
            .output()?;

        if !output.status.success() {
            return Err(AppError::Message(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        Ok(parse_launcher_activities(
            serial,
            &String::from_utf8_lossy(&output.stdout),
        ))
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

            let component = trimmed.split_whitespace().last().unwrap_or(trimmed);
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
