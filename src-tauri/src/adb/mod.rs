use crate::error::{AppError, AppResult};
use crate::models::{AppEntry, DeviceDisplay, DeviceInfo, DeviceState, LaunchProfile};
use std::fs;
use std::path::{Path, PathBuf};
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApkBadging {
    pub label: Option<String>,
    pub icon_path: Option<String>,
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

    pub fn enrich_apps_with_apk_metadata(
        &self,
        serial: &str,
        apps: &mut [AppEntry],
        aapt_path: &str,
        cache_dir: &Path,
    ) {
        if aapt_path.trim().is_empty() || !Path::new(aapt_path).exists() {
            return;
        }

        let mut metadata_by_package = std::collections::BTreeMap::new();
        for package_name in apps.iter().map(|app| app.package_name.clone()) {
            if metadata_by_package.contains_key(&package_name) {
                continue;
            }

            let metadata = self
                .cached_package_apk(serial, &package_name, cache_dir)
                .and_then(|apk_path| {
                    dump_badging(aapt_path, &apk_path).map(|badging| (apk_path, badging))
                });
            metadata_by_package.insert(package_name, metadata);
        }

        for app in apps {
            let Some(Some((apk_path, badging))) = metadata_by_package.get(&app.package_name) else {
                continue;
            };

            if let Some(label) = &badging.label {
                app.label = label.clone();
            }

            if let Some(icon_path) = &badging.icon_path {
                if let Some(icon_cache_path) = extract_apk_icon(
                    apk_path,
                    icon_path,
                    aapt_path,
                    serial,
                    &app.package_name,
                    cache_dir,
                ) {
                    app.icon_cache_path = Some(icon_cache_path.to_string_lossy().to_string());
                }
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

    fn cached_package_apk(
        &self,
        serial: &str,
        package_name: &str,
        cache_dir: &Path,
    ) -> Option<PathBuf> {
        let package_dir = cache_dir
            .join(sanitize_path_segment(serial))
            .join(sanitize_path_segment(package_name));
        let apk_path = package_dir.join("base.apk");
        if apk_path.exists() {
            return Some(apk_path);
        }

        fs::create_dir_all(&package_dir).ok()?;
        let remote_path = self.package_base_apk_path(serial, package_name)?;
        let local_path = apk_path.to_string_lossy().to_string();
        let output = self
            .command()
            .args(["-s", serial, "pull", &remote_path, &local_path])
            .output()
            .ok()?;

        output.status.success().then_some(apk_path)
    }

    fn package_base_apk_path(&self, serial: &str, package_name: &str) -> Option<String> {
        let output = self
            .command()
            .args(["-s", serial, "shell", "pm", "path", package_name])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }

        String::from_utf8_lossy(&output.stdout)
            .lines()
            .find_map(|line| line.trim().strip_prefix("package:").map(str::to_string))
            .filter(|path| path.ends_with(".apk"))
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

pub fn parse_aapt_badging(output: &str) -> ApkBadging {
    ApkBadging {
        label: parse_aapt_label(output),
        icon_path: parse_aapt_icon(output),
    }
}

fn parse_aapt_label(output: &str) -> Option<String> {
    output
        .lines()
        .find_map(|line| {
            (line.starts_with("application-label-zh") || line.starts_with("application-label-cn"))
                .then(|| extract_single_quoted_value(line))
                .flatten()
        })
        .or_else(|| {
            output
                .lines()
                .find(|line| line.starts_with("application-label:"))
                .and_then(extract_single_quoted_value)
        })
}

fn parse_aapt_icon(output: &str) -> Option<String> {
    output
        .lines()
        .rev()
        .find(|line| line.starts_with("application-icon-"))
        .and_then(extract_single_quoted_value)
        .or_else(|| {
            output
                .lines()
                .find(|line| line.starts_with("application:"))
                .and_then(extract_icon_value)
        })
}

fn extract_single_quoted_value(line: &str) -> Option<String> {
    let start = line.find('\'')? + 1;
    let end = line[start..].find('\'')? + start;
    let value = line[start..end].trim();
    (!value.is_empty()).then_some(value.to_string())
}

fn extract_icon_value(line: &str) -> Option<String> {
    let marker = " icon='";
    let start = line.find(marker)? + marker.len();
    let end = line[start..].find('\'')? + start;
    Some(line[start..end].to_string())
}

fn dump_badging(aapt_path: &str, apk_path: &Path) -> Option<ApkBadging> {
    let apk = apk_path.to_string_lossy().to_string();
    let output = hidden_command(aapt_path)
        .args(["dump", "badging", &apk])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    Some(parse_aapt_badging(&String::from_utf8_lossy(&output.stdout)))
}

fn extract_apk_icon(
    apk_path: &Path,
    icon_path: &str,
    aapt_path: &str,
    serial: &str,
    package_name: &str,
    cache_dir: &Path,
) -> Option<PathBuf> {
    if !is_renderable_image_path(icon_path) {
        if let Some(svg) = render_xml_icon_as_svg(apk_path, icon_path, aapt_path) {
            let icon_cache_path = cache_dir
                .join(sanitize_path_segment(serial))
                .join(sanitize_path_segment(package_name))
                .join("icon.svg");
            fs::write(&icon_cache_path, svg).ok()?;
            return Some(icon_cache_path);
        }
    }

    let renderable_icon_path = if is_renderable_image_path(icon_path) {
        icon_path.to_string()
    } else {
        resolve_renderable_icon_path(apk_path, icon_path, aapt_path)?
    };

    let extension = Path::new(&renderable_icon_path)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("png");
    let icon_cache_path = cache_dir
        .join(sanitize_path_segment(serial))
        .join(sanitize_path_segment(package_name))
        .join(format!("icon.{extension}"));

    let apk = apk_path.to_string_lossy().to_string();
    let output = hidden_command("tar.exe")
        .args(["-xOf", &apk, &renderable_icon_path])
        .output()
        .ok()?;
    if !output.status.success() || output.stdout.is_empty() {
        return None;
    }

    fs::write(&icon_cache_path, output.stdout).ok()?;
    Some(icon_cache_path)
}

fn render_xml_icon_as_svg(apk_path: &Path, icon_path: &str, aapt_path: &str) -> Option<String> {
    let icon_xml = dump_xmltree(apk_path, icon_path, aapt_path)?;
    if icon_xml.contains("E: adaptive-icon") {
        return render_adaptive_icon_svg(apk_path, &icon_xml, aapt_path);
    }

    parse_vector_xmltree(&icon_xml).map(|vector| vector.to_svg())
}

fn render_adaptive_icon_svg(apk_path: &Path, icon_xml: &str, aapt_path: &str) -> Option<String> {
    let referenced_ids = parse_xmltree_resource_ids(icon_xml);
    if referenced_ids.is_empty() {
        return None;
    }

    let aapt2_path = sibling_aapt2_path(aapt_path)?;
    let resources = dump_aapt2_resource_files(apk_path, &aapt2_path)?;
    let mut vectors = Vec::new();

    for id in referenced_ids {
        let Some(resource) = resources.iter().find(|resource| resource.id == id) else {
            continue;
        };
        if !resource.file_type.eq_ignore_ascii_case("XML") {
            continue;
        }
        let Some(xml) = dump_xmltree(apk_path, &resource.path, aapt_path) else {
            continue;
        };
        if let Some(vector) = parse_vector_xmltree(&xml) {
            vectors.push(vector);
        }
    }

    (!vectors.is_empty()).then(|| compose_adaptive_svg(&vectors))
}

fn dump_xmltree(apk_path: &Path, xml_path: &str, aapt_path: &str) -> Option<String> {
    let apk = apk_path.to_string_lossy().to_string();
    let output = hidden_command(aapt_path)
        .args(["dump", "xmltree", &apk, xml_path])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    Some(String::from_utf8_lossy(&output.stdout).to_string())
}

fn is_renderable_image_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|value| value.to_str())
        .map(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "png" | "webp" | "jpg" | "jpeg"
            )
        })
        .unwrap_or(false)
}

fn resolve_renderable_icon_path(
    apk_path: &Path,
    icon_path: &str,
    aapt_path: &str,
) -> Option<String> {
    let referenced_ids = dump_xml_referenced_resource_ids(apk_path, icon_path, aapt_path);
    let aapt2_path = sibling_aapt2_path(aapt_path)?;
    let resources = dump_aapt2_resource_files(apk_path, &aapt2_path)?;
    choose_best_icon_resource(&resources, &referenced_ids).map(|resource| resource.path.clone())
}

fn dump_xml_referenced_resource_ids(
    apk_path: &Path,
    icon_path: &str,
    aapt_path: &str,
) -> Vec<String> {
    dump_xmltree(apk_path, icon_path, aapt_path)
        .map(|output| parse_xmltree_resource_ids(&output))
        .unwrap_or_default()
}

pub(crate) fn parse_xmltree_resource_ids(output: &str) -> Vec<String> {
    output
        .lines()
        .filter_map(|line| {
            let marker = "=@";
            let start = line.find(marker)? + marker.len();
            let id = line[start..]
                .chars()
                .take_while(|ch| ch.is_ascii_hexdigit() || *ch == 'x')
                .collect::<String>();
            (!id.is_empty()).then_some(id.to_ascii_lowercase())
        })
        .collect()
}

fn sibling_aapt2_path(aapt_path: &str) -> Option<PathBuf> {
    let aapt = Path::new(aapt_path);
    let file_name = if cfg!(windows) { "aapt2.exe" } else { "aapt2" };
    let candidate = aapt
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join(file_name);
    candidate.exists().then_some(candidate)
}

fn dump_aapt2_resource_files(apk_path: &Path, aapt2_path: &Path) -> Option<Vec<Aapt2ResourceFile>> {
    let apk = apk_path.to_string_lossy().to_string();
    let aapt2 = aapt2_path.to_string_lossy().to_string();
    let output = hidden_command(&aapt2)
        .args(["dump", "resources", &apk])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }

    Some(parse_aapt2_resource_files(&String::from_utf8_lossy(
        &output.stdout,
    )))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Aapt2ResourceFile {
    pub id: String,
    pub name: String,
    pub config: String,
    pub path: String,
    pub file_type: String,
}

pub(crate) fn parse_aapt2_resource_files(output: &str) -> Vec<Aapt2ResourceFile> {
    let mut files = Vec::new();
    let mut current_id: Option<String> = None;
    let mut current_name: Option<String> = None;

    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("resource ") {
            let mut parts = rest.split_whitespace();
            current_id = parts.next().map(|value| value.to_ascii_lowercase());
            current_name = parts.next().map(str::to_string);
            continue;
        }

        if !trimmed.contains("(file)") {
            continue;
        }

        let (Some(id), Some(name)) = (&current_id, &current_name) else {
            continue;
        };
        let Some(file_marker) = trimmed.find("(file)") else {
            continue;
        };
        let before_file = trimmed[..file_marker].trim();
        let config = before_file
            .strip_prefix('(')
            .and_then(|value| value.strip_suffix(')'))
            .unwrap_or("")
            .to_string();
        let file_rest = trimmed[file_marker + "(file)".len()..].trim();
        let Some((path, type_part)) = file_rest.split_once(" type=") else {
            continue;
        };

        files.push(Aapt2ResourceFile {
            id: id.clone(),
            name: name.clone(),
            config,
            path: path.trim().to_string(),
            file_type: type_part.trim().to_ascii_uppercase(),
        });
    }

    files
}

fn choose_best_icon_resource<'a>(
    resources: &'a [Aapt2ResourceFile],
    referenced_ids: &[String],
) -> Option<&'a Aapt2ResourceFile> {
    resources
        .iter()
        .filter(|resource| {
            is_renderable_image_path(&resource.path)
                || matches!(resource.file_type.as_str(), "PNG" | "WEBP" | "JPEG" | "JPG")
        })
        .max_by_key(|resource| icon_resource_score(resource, referenced_ids))
}

fn icon_resource_score(resource: &Aapt2ResourceFile, referenced_ids: &[String]) -> i32 {
    let mut score = 0;
    let name = resource.name.to_ascii_lowercase();
    let config = resource.config.to_ascii_lowercase();

    if referenced_ids.iter().any(|id| id == &resource.id) {
        score += 1000;
    }
    if name.contains("ic_launcher") {
        score += 160;
    } else if name.contains("launcher") {
        score += 120;
    }
    if name.contains("foreground") || name.contains("component") {
        score += 40;
    }
    if name.contains("logo") {
        score += 40;
    }
    if name.contains("icon") {
        score += 15;
    }
    if name.contains("background") {
        score -= 80;
    }
    if config.contains("xxxhdpi") {
        score += 40;
    } else if config.contains("xxhdpi") {
        score += 30;
    } else if config.contains("xhdpi") {
        score += 20;
    } else if config.contains("hdpi") {
        score += 10;
    }

    score
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VectorDrawable {
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub paths: Vec<VectorPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VectorPath {
    pub fill_color: String,
    pub path_data: String,
    pub translate_x: f32,
    pub translate_y: f32,
}

impl VectorDrawable {
    fn to_svg(&self) -> String {
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}">"#,
            trim_float(self.viewport_width),
            trim_float(self.viewport_height)
        );
        append_vector_paths(&mut svg, self);
        svg.push_str("</svg>");
        svg
    }
}

pub(crate) fn parse_vector_xmltree(output: &str) -> Option<VectorDrawable> {
    if !output.contains("E: vector") {
        return None;
    }

    let mut viewport_width = None;
    let mut viewport_height = None;
    let mut current_translate_x = 0.0;
    let mut current_translate_y = 0.0;
    let mut current_path: Option<VectorPath> = None;
    let mut paths = Vec::new();

    for line in output.lines() {
        let trimmed = line.trim();

        if trimmed.starts_with("E: path") {
            if let Some(path) = current_path.take() {
                if !path.path_data.is_empty() {
                    paths.push(path);
                }
            }
            current_path = Some(VectorPath {
                fill_color: "#000000".to_string(),
                path_data: String::new(),
                translate_x: current_translate_x,
                translate_y: current_translate_y,
            });
            continue;
        }

        if trimmed.contains("android:viewportWidth") {
            viewport_width = parse_aapt_float(trimmed).or(viewport_width);
            continue;
        }

        if trimmed.contains("android:viewportHeight") {
            viewport_height = parse_aapt_float(trimmed).or(viewport_height);
            continue;
        }

        if trimmed.contains("android:translateX") {
            current_translate_x = parse_aapt_float(trimmed).unwrap_or(0.0);
            continue;
        }

        if trimmed.contains("android:translateY") {
            current_translate_y = parse_aapt_float(trimmed).unwrap_or(0.0);
            continue;
        }

        if trimmed.contains("android:fillColor") {
            if let Some(path) = &mut current_path {
                if let Some(color) = parse_aapt_color(trimmed) {
                    path.fill_color = color;
                }
            }
            continue;
        }

        if trimmed.contains("android:pathData") {
            if let Some(path) = &mut current_path {
                if let Some(path_data) = extract_double_quoted_value(trimmed) {
                    path.path_data = path_data;
                }
            }
        }
    }

    if let Some(path) = current_path {
        if !path.path_data.is_empty() {
            paths.push(path);
        }
    }

    Some(VectorDrawable {
        viewport_width: viewport_width?,
        viewport_height: viewport_height?,
        paths,
    })
}

fn parse_aapt_float(line: &str) -> Option<f32> {
    let marker = "(type 0x4)0x";
    let start = line.find(marker)? + marker.len();
    let hex = line[start..]
        .chars()
        .take_while(|ch| ch.is_ascii_hexdigit())
        .collect::<String>();
    let bits = u32::from_str_radix(&hex, 16).ok()?;
    Some(f32::from_bits(bits))
}

fn parse_aapt_color(line: &str) -> Option<String> {
    let marker = "(type 0x1d)0x";
    let start = line.find(marker)? + marker.len();
    let hex = line[start..]
        .chars()
        .take_while(|ch| ch.is_ascii_hexdigit())
        .collect::<String>();
    if hex.len() == 8 {
        Some(format!("#{}", &hex[2..]))
    } else if hex.len() == 6 {
        Some(format!("#{hex}"))
    } else {
        None
    }
}

fn extract_double_quoted_value(line: &str) -> Option<String> {
    let start = line.find('"')? + 1;
    let end = line[start..].find('"')? + start;
    Some(line[start..end].to_string())
}

fn compose_adaptive_svg(vectors: &[VectorDrawable]) -> String {
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 108 108" width="108" height="108">"#,
    );
    svg.push_str(r#"<clipPath id="mask"><rect width="108" height="108" rx="24" ry="24"/></clipPath><g clip-path="url(#mask)">"#);
    for vector in vectors {
        svg.push_str(&format!(
            r#"<svg x="0" y="0" width="108" height="108" viewBox="0 0 {} {}">"#,
            trim_float(vector.viewport_width),
            trim_float(vector.viewport_height)
        ));
        append_vector_paths(&mut svg, vector);
        svg.push_str("</svg>");
    }
    svg.push_str("</g></svg>");
    svg
}

fn append_vector_paths(svg: &mut String, vector: &VectorDrawable) {
    for path in &vector.paths {
        let transform = if path.translate_x != 0.0 || path.translate_y != 0.0 {
            format!(
                r#" transform="translate({} {})""#,
                trim_float(path.translate_x),
                trim_float(path.translate_y)
            )
        } else {
            String::new()
        };
        svg.push_str(&format!(
            r#"<path fill="{}" d="{}"{} />"#,
            escape_svg_attr(&path.fill_color),
            escape_svg_attr(&path.path_data),
            transform
        ));
    }
}

fn trim_float(value: f32) -> String {
    let mut value = format!("{value:.3}");
    while value.contains('.') && value.ends_with('0') {
        value.pop();
    }
    value.trim_end_matches('.').to_string()
}

fn escape_svg_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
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
