//! Orphan process scanner — finds scrcpy windows that survived a previous
//! instance of the app (crash, force-kill, or unclean shutdown) and makes them
//! trackable by the current `ProcessManager`.
//!
//! On non-Windows platforms this module is a no-op.

use crate::models::{LaunchProfile, RunningWindow, RunningWindowState};
use chrono::Utc;
use uuid::Uuid;

/// Parsed info about a surviving scrcpy process.
pub struct OrphanInfo {
    pub pid: u32,
    pub device_serial: String,
    pub package_name: String,
    pub title: String,
    pub profile: LaunchProfile,
}

#[cfg(windows)]
mod platform {
    use super::OrphanInfo;
    use crate::models::{LaunchProfile, VirtualDisplayDefaults, WindowDefaults};
    use std::process::Command;

    extern "system" {
        fn WaitForSingleObject(handle: *mut std::ffi::c_void, milliseconds: u32) -> u32;
        fn TerminateProcess(handle: *mut std::ffi::c_void, exit_code: u32) -> i32;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> *mut std::ffi::c_void;
    }

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const SYNCHRONIZE: u32 = 0x00100000;
    const PROCESS_TERMINATE: u32 = 0x0001;
    const WAIT_OBJECT_0: u32 = 0;

    /// Open a process handle suitable for wait + terminate.
    /// Returns 0 if the process no longer exists or access is denied.
    pub fn open_process_handle(pid: u32) -> isize {
        unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE | PROCESS_TERMINATE,
                0,
                pid,
            ) as isize
        }
    }

    /// Raw process handle owned by a `ManagedChild` for an adopted orphan.
    /// Stores the handle as `isize` so the type is `Send + Sync` (required by
    /// Tauri managed state).
    pub struct AdoptedHandle {
        handle: isize,
        pid: u32,
    }

    impl AdoptedHandle {
        pub fn new(handle: isize, pid: u32) -> Self {
            Self { handle, pid }
        }

        pub fn pid(&self) -> u32 {
            self.pid
        }

        fn as_ptr(&self) -> *mut std::ffi::c_void {
            self.handle as *mut std::ffi::c_void
        }

        /// Returns `true` if the process has exited.
        pub fn try_wait(&self) -> bool {
            if self.handle == 0 {
                return true; // handle was invalid — treat as exited
            }
            unsafe { WaitForSingleObject(self.as_ptr(), 0) == WAIT_OBJECT_0 }
        }

        /// Terminate the process.
        pub fn kill(&self) {
            if self.handle == 0 {
                return;
            }
            unsafe {
                TerminateProcess(self.as_ptr(), 1);
            }
        }

        /// Block until the process exits.
        pub fn wait(&self) {
            if self.handle == 0 {
                return;
            }
            unsafe {
                WaitForSingleObject(self.as_ptr(), 0xFFFF_FFFF);
            }
        }
    }

    impl Drop for AdoptedHandle {
        fn drop(&mut self) {
            if self.handle != 0 {
                unsafe {
                    CloseHandle(self.as_ptr());
                }
            }
        }
    }

    // SAFETY: Windows process handles are thread-safe kernel objects.
    unsafe impl Send for AdoptedHandle {}
    unsafe impl Sync for AdoptedHandle {}

    /// Scan for orphan scrcpy processes using PowerShell + CIM.
    /// Returns parsed info for each scrcpy process found.
    pub fn scan_orphans() -> Vec<OrphanInfo> {
        let output = match Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "Get-CimInstance Win32_Process -Filter \"Name='scrcpy.exe'\" | Select-Object ProcessId,CommandLine | ConvertTo-Csv -NoTypeInformation",
            ])
            .output()
        {
            Ok(output) if output.status.success() => output.stdout,
            _ => return Vec::new(),
        };

        let stdout = String::from_utf8_lossy(&output);
        let mut orphans = Vec::new();

        // Skip CSV header line: "ProcessId","CommandLine"
        for line in stdout.lines().skip(1) {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let (pid_str, cmdline) = parse_csv_row(line);
            let pid: u32 = match pid_str.trim_matches('"').parse() {
                Ok(pid) => pid,
                Err(_) => continue,
            };
            if let Some(info) = parse_scrcpy_cmdline(pid, cmdline) {
                orphans.push(info);
            }
        }

        orphans
    }

    /// Parse a CSV row like `"1234","scrcpy -s emulator-5554 ..."`
    fn parse_csv_row(line: &str) -> (&str, &str) {
        // Format: "PID","command line with, possible commas"
        // Split on first `","`
        if let Some(pos) = line.find("\",\"") {
            let pid_part = &line[..pos + 1]; // includes the closing quote
            let cmd_part = &line[pos + 3..]; // skip `","`
            // Strip trailing quote from cmd_part
            let cmd_part = cmd_part.strip_suffix('"').unwrap_or(cmd_part);
            (pid_part, cmd_part)
        } else {
            (line, "")
        }
    }

    /// Parse scrcpy command-line arguments to extract device serial, package
    /// name, title, and window geometry.
    fn parse_scrcpy_cmdline(pid: u32, cmdline: &str) -> Option<OrphanInfo> {
        // scrcpy -s DEVICE_SERIAL --window-title TITLE --new-display=WxH[/DPI]
        //        --start-app=+PACKAGE [--window-x X] [--window-y Y]
        //        [--window-width W] [--window-height H] ...
        let mut device_serial = String::new();
        let mut title = String::new();
        let mut package_name = String::new();
        let mut window_x: Option<i32> = None;
        let mut window_y: Option<i32> = None;
        let mut window_width: Option<u32> = None;
        let mut window_height: Option<u32> = None;

        let args: Vec<&str> = cmdline.split_whitespace().collect();
        // Skip argv[0] (scrcpy path); handle both "scrcpy.exe" and full paths.
        let args: Vec<&str> = if args.first().map(|a| a.ends_with("scrcpy.exe") || a.ends_with("scrcpy")).unwrap_or(false) {
            args[1..].to_vec()
        } else {
            // The path may contain "scrcpy.exe" somewhere; find the executable
            // and skip everything before and including it.
            let start = args.iter().position(|a| a.contains("scrcpy.exe") || a.ends_with("scrcpy"));
            match start {
                Some(i) => args[i + 1..].to_vec(),
                None => return None,
            }
        };

        let mut i = 0;
        while i < args.len() {
            match args[i] {
                "-s" => {
                    i += 1;
                    if i < args.len() {
                        device_serial = args[i].to_string();
                    }
                }
                "--window-title" => {
                    i += 1;
                    if i < args.len() {
                        title = args[i].to_string();
                    }
                }
                arg if arg.starts_with("--start-app=+") => {
                    package_name = arg[13..].to_string();
                }
                "--window-x" => {
                    i += 1;
                    if i < args.len() {
                        window_x = args[i].parse().ok();
                    }
                }
                "--window-y" => {
                    i += 1;
                    if i < args.len() {
                        window_y = args[i].parse().ok();
                    }
                }
                "--window-width" => {
                    i += 1;
                    if i < args.len() {
                        window_width = args[i].parse().ok();
                    }
                }
                "--window-height" => {
                    i += 1;
                    if i < args.len() {
                        window_height = args[i].parse().ok();
                    }
                }
                _ => {}
            }
            i += 1;
        }

        if device_serial.is_empty() || package_name.is_empty() {
            return None;
        }

        let pkg_for_title = package_name.clone();
        Some(OrphanInfo {
            pid,
            device_serial,
            package_name,
            title: if title.is_empty() { pkg_for_title } else { title },
            profile: LaunchProfile {
                virtual_display: VirtualDisplayDefaults::default(),
                window: WindowDefaults {
                    x: window_x,
                    y: window_y,
                    width: window_width,
                    height: window_height,
                },
                input: Default::default(),
                ..Default::default()
            },
        })
    }
}

#[cfg(not(windows))]
mod platform {
    use super::OrphanInfo;

    /// On non-Windows: orphan scanning is not implemented.
    pub fn scan_orphans() -> Vec<OrphanInfo> {
        Vec::new()
    }

    /// Stub — returns 0 (invalid handle).
    pub fn open_process_handle(_pid: u32) -> isize {
        0
    }

    /// Stub type for non-Windows builds.
    pub struct AdoptedHandle;
}

/// Public entry point — returns info for every surviving scrcpy process.
pub fn scan_orphan_scrcpy_processes() -> Vec<OrphanInfo> {
    platform::scan_orphans()
}

/// Create a `RunningWindow` from orphan info. The `activity_name` is left
/// empty — it will be filled in when the frontend runs its normal `scan_apps`.
pub fn build_running_window(info: &OrphanInfo) -> RunningWindow {
    RunningWindow {
        id: Uuid::new_v4().to_string(),
        device_serial: info.device_serial.clone(),
        device_display_name: info.device_serial.clone(), // will be refined by frontend
        package_name: info.package_name.clone(),
        activity_name: String::new(), // unknown — frontend will fill
        title: info.title.clone(),
        pid: info.pid,
        started_at: Utc::now(), // approximate — actual start time is unknown
        profile: info.profile.clone(),
        state: RunningWindowState::Running,
    }
}

// ── Re-exports ────────────────────────────────────────────────────────────

#[cfg(windows)]
pub use platform::AdoptedHandle;

#[cfg(windows)]
pub use platform::open_process_handle;
