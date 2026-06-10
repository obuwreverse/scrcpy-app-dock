use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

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

/// Reset the install-failed flag so we retry on next enrichment attempt.
pub(crate) fn reset_bridge_install_failed() {
    BRIDGE_INSTALL_FAILED.store(false, Ordering::Relaxed);
}

pub(crate) fn ensure_bridge_installed(adb_path: &str, serial: &str) -> bool {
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

/// Query the bridge for label + base64 icon in a single `content query` call,
/// decode PNG to cache dir.
/// Returns the label if successful (icon is written to {cache_dir}/{pkg}.png).
pub(crate) fn bridge_fetch_label_and_icon(
    adb_path: &str, serial: &str, package_name: &str, cache_dir: &Path,
) -> Option<String> {
    let uri = format!("content://{}/{}", BRIDGE_AUTHORITY, package_name);
    let out = hidden_command(adb_path)
        .args(["-s", serial, "shell", "content", "query", "--uri", &uri, "--projection", "label,icon_png"])
        .output().ok()?;
    if !out.status.success() { return None; }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let label = parse_cursor_column(&stdout, "label")?;

    if let Some(b64) = parse_cursor_column(&stdout, "icon_png") {
        use base64::Engine;
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&b64) {
            let target = bridge_icon_path(cache_dir, package_name);
            let _ = fs::create_dir_all(cache_dir);
            let _ = fs::write(&target, &bytes);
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

/// Platform-aware hidden command (no console window on Windows).
pub(crate) fn hidden_command(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
