mod bridge;
pub mod notifications;
pub mod parse;

use crate::error::{AppError, AppResult};
use crate::models::{AppEntry, DeviceDisplay, DeviceInfo, DeviceState};
use std::path::Path;
use std::process::Command;

// Re-exports — keep the public API unchanged
pub use notifications::{parse_adb_notifications, AdbNotification};
pub use parse::{
    format_device_display_name, launch_profile_from_display, parse_adb_devices,
    parse_launcher_activities, parse_wm_density, parse_wm_size,
};
pub(crate) use parse::canonical_adb_device_identity;
pub(crate) use bridge::bridge_icon_path;

use bridge::{
    bridge_fetch_label_and_icon, ensure_bridge_installed, hidden_command,
    reset_bridge_install_failed,
};

pub struct AdbAdapter {
    adb_path: String,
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

        // Reset bridge install flag when device list changes — devices may have
        // been reconnected and now allow installs.
        if !devices.is_empty() {
            reset_bridge_install_failed();
        }

        for device in devices.iter_mut() {
            if device.state != DeviceState::Connected {
                continue;
            }

            // Batch property + display queries into a single adb shell call
            self.enrich_device_info(device);
            device.display_name = format_device_display_name(
                &device.serial,
                device.manufacturer.clone(),
                device.model.clone(),
            );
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
            let apps = parse::with_launch_profile(
                parse_launcher_activities(serial, &String::from_utf8_lossy(&detailed.stdout)),
                launch_profile.clone(),
            );
            if !apps.is_empty() {
                return Ok(apps);
            }
        }

        let primary = self.command().args(primary_args).output()?;

        if primary.status.success() {
            let apps = parse::with_launch_profile(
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

        Ok(parse::with_launch_profile(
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

        Ok(notifications::parse_adb_notifications(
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
        let results = Arc::new(std::sync::Mutex::new(Vec::new()));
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
                        results.lock().expect("bridge results lock poisoned").push((pkg, label));
                    });
                }
            });
        }

        let results = Arc::try_unwrap(results)
            .expect("Arc still referenced after scope end")
            .into_inner()
            .expect("bridge results lock poisoned");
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

    /// Batch read device properties and display info in a single adb shell call.
    /// Runs: `getprop ro.product.manufacturer; getprop ro.product.model; wm size; wm density`
    fn enrich_device_info(&self, device: &mut DeviceInfo) {
        let output = match self
            .command()
            .args([
                "-s",
                &device.serial,
                "shell",
                "getprop ro.product.manufacturer; getprop ro.product.model; wm size; wm density",
            ])
            .output()
        {
            Ok(o) if o.status.success() => o,
            _ => return,
        };

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut lines = stdout.lines();

        device.manufacturer = lines
            .next()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        device.model = lines
            .next()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        // wm size and wm density are parsed from remaining lines
        let remaining: Vec<&str> = lines.collect();
        let remaining_str = remaining.join("\n");
        device.display = parse_wm_size(&remaining_str).map(|(width, height)| DeviceDisplay {
            width,
            height,
            dpi: parse_wm_density(&remaining_str),
        });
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
