pub mod orphan;

use crate::error::{AppError, AppResult};
use crate::models::{LaunchRequest, RunningWindow, RunningWindowState};
use crate::scrcpy::ScrcpyAdapter;
use chrono::Utc;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RunningWindowKey {
    device_serial: String,
    package_name: String,
}

impl RunningWindowKey {
    pub fn new(device_serial: &str, package_name: &str, _activity_name: &str) -> Self {
        Self {
            device_serial: device_serial.to_string(),
            package_name: package_name.to_string(),
        }
    }

    pub fn as_string(&self) -> String {
        format!("{}|{}", self.device_serial, self.package_name)
    }
}

struct ManagedChild {
    child: Option<Child>,
    /// Handle for an adopted orphan process (Windows only).  When set, the
    /// process was started by a previous app instance and we "adopt" it so
    /// that wait / kill / geometry-refresh still work.
    #[cfg(windows)]
    adopted: Option<orphan::AdoptedHandle>,
    window: RunningWindow,
}

/// Returns `true` when the entry has *no* live process handle at all.
fn is_disconnected(entry: &ManagedChild) -> bool {
    entry.child.is_none()
        && !cfg_has_adopted(entry)
}

#[cfg(windows)]
fn cfg_has_adopted(entry: &ManagedChild) -> bool {
    entry.adopted.is_some()
}

#[cfg(not(windows))]
fn cfg_has_adopted(_entry: &ManagedChild) -> bool {
    false
}

#[cfg(windows)]
fn cfg_kill_adopted(entry: &mut ManagedChild) {
    if let Some(adopted) = entry.adopted.as_ref() {
        adopted.kill();
    }
}

#[cfg(not(windows))]
fn cfg_kill_adopted(_entry: &mut ManagedChild) {}

#[cfg(windows)]
fn cfg_wait_adopted(entry: &mut ManagedChild) {
    if let Some(adopted) = entry.adopted.as_ref() {
        adopted.wait();
    }
}

#[cfg(not(windows))]
fn cfg_wait_adopted(_entry: &mut ManagedChild) {}

#[cfg(windows)]
fn cfg_try_wait_adopted(entry: &mut ManagedChild) -> Option<bool> {
    entry.adopted.as_ref().map(|a| a.try_wait())
}

#[cfg(not(windows))]
fn cfg_try_wait_adopted(_entry: &mut ManagedChild) -> Option<bool> {
    None
}

#[cfg(windows)]
fn cfg_take_adopted(entry: &mut ManagedChild) {
    entry.adopted = None;
}

#[cfg(not(windows))]
fn cfg_take_adopted(_entry: &mut ManagedChild) {}

#[derive(Default)]
pub struct ProcessManager {
    children: BTreeMap<RunningWindowKey, ManagedChild>,
}

impl ProcessManager {
    pub fn list(&mut self) -> Vec<RunningWindow> {
        self.refresh_exited();
        self.children
            .values()
            .map(|entry| entry.window.clone())
            .collect()
    }

    /// Refresh window geometry for all running windows (expensive — Win32 EnumWindows).
    /// Call only on-demand, not in hot polling paths.
    pub fn refresh_geometry(&mut self) {
        self.refresh_window_geometry();
    }

    /// Scan for scrcpy processes left behind by a previous instance and
    /// add them to the tracked child set.  Safe to call multiple times
    /// (duplicates are skipped via `RunningWindowKey`).
    pub fn adopt_orphans(&mut self) {
        let orphans = orphan::scan_orphan_scrcpy_processes();
        if orphans.is_empty() {
            return;
        }

        self.refresh_exited();

        for info in orphans {
            let key = RunningWindowKey::new(&info.device_serial, &info.package_name, "");

            // Skip if we already track this key.
            if self.children.contains_key(&key) {
                continue;
            }

            #[cfg(windows)]
            let handle = orphan::open_process_handle(info.pid);

            #[cfg(windows)]
            let adopted = (handle != 0).then(|| orphan::AdoptedHandle::new(handle, info.pid));

            let window = orphan::build_running_window(&info);

            self.children.insert(
                key,
                ManagedChild {
                    child: None,
                    #[cfg(windows)]
                    adopted,
                    window,
                },
            );
        }
    }

    pub fn launch(
        &mut self,
        adapter: &ScrcpyAdapter,
        request: LaunchRequest,
        device_display_name: String,
        stderr_log_path: Option<PathBuf>,
    ) -> AppResult<RunningWindow> {
        let args = adapter.build_args(&request);
        self.launch_with_args(adapter, &args, request, device_display_name, stderr_log_path)
    }

    pub fn launch_with_args(
        &mut self,
        adapter: &ScrcpyAdapter,
        args: &[String],
        request: LaunchRequest,
        device_display_name: String,
        stderr_log_path: Option<PathBuf>,
    ) -> AppResult<RunningWindow> {
        self.refresh_exited();
        let key = RunningWindowKey::new(
            &request.device_serial,
            &request.package_name,
            &request.activity_name,
        );

        if let Some(existing) = self.children.get(&key) {
            if matches!(
                existing.window.state,
                RunningWindowState::Starting | RunningWindowState::Running
            ) {
                return Ok(existing.window.clone());
            }
        }
        self.children.remove(&key);

        let stderr = match stderr_log_path {
            Some(path) => {
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                let file = OpenOptions::new().create(true).append(true).open(path)?;
                Stdio::from(file)
            }
            None => Stdio::null(),
        };

        let child = hidden_command(adapter.path())
            .args(args.iter().cloned())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()?;

        let window = RunningWindow {
            id: Uuid::new_v4().to_string(),
            device_serial: request.device_serial.clone(),
            device_display_name,
            package_name: request.package_name.clone(),
            activity_name: request.activity_name.clone(),
            title: request.title.clone(),
            pid: child.id(),
            started_at: Utc::now(),
            profile: request.profile,
            state: RunningWindowState::Running,
        };

        self.children.insert(
            key,
            ManagedChild {
                child: Some(child),
                #[cfg(windows)]
                adopted: None,
                window: window.clone(),
            },
        );

        Ok(window)
    }

    pub fn close(&mut self, id: &str) -> AppResult<Option<RunningWindow>> {
        self.refresh_window_geometry();
        let key = self
            .children
            .iter()
            .find_map(|(key, entry)| (entry.window.id == id).then(|| key.clone()))
            .ok_or_else(|| AppError::Message(format!("running window not found: {id}")))?;

        if let Some(mut entry) = self.children.remove(&key) {
            let closed = entry.window.clone();
            let has_child = entry.child.take().is_some();
            cfg_kill_adopted(&mut entry);
            cfg_wait_adopted(&mut entry);
            cfg_take_adopted(&mut entry);
            if has_child {
                return Ok(Some(closed));
            }
            if is_disconnected(&entry) {
                return Ok(Some(closed));
            }
            return Ok(Some(closed));
        }

        Ok(None)
    }

    pub fn close_all(&mut self) -> Vec<RunningWindow> {
        self.refresh_window_geometry();
        let mut closed = Vec::new();
        for (_, mut entry) in std::mem::take(&mut self.children) {
            closed.push(entry.window.clone());
            if let Some(mut child) = entry.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            cfg_kill_adopted(&mut entry);
            cfg_wait_adopted(&mut entry);
            cfg_take_adopted(&mut entry);
        }
        closed
    }

    fn refresh_window_geometry(&mut self) {
        for entry in self.children.values_mut() {
            if is_disconnected(entry) {
                continue;
            }
            if let Some(window) = crate::window_geometry::launch_window_for_pid(entry.window.pid) {
                entry.window.profile.window = window;
            }
        }
    }

    fn refresh_exited(&mut self) {
        let mut finished = Vec::new();
        for (key, entry) in self.children.iter_mut() {
            // Check owned child.
            let owned_exited = match entry.child.as_mut() {
                Some(child) => match child.try_wait() {
                    Ok(Some(status)) => {
                        entry.window.state = if status.success() {
                            RunningWindowState::Exited
                        } else {
                            RunningWindowState::Failed
                        };
                        entry.child = None;
                        true
                    }
                    Ok(None) => false,
                    Err(_) => {
                        entry.window.state = RunningWindowState::Failed;
                        entry.child = None;
                        true
                    }
                },
                None => false,
            };

            // Check adopted handle.
            let adopted_exited = match cfg_try_wait_adopted(entry) {
                Some(true) => {
                    entry.window.state = RunningWindowState::Exited;
                    cfg_take_adopted(entry);
                    true
                }
                Some(false) => false,
                None => false,
            };

            if (owned_exited || adopted_exited) && is_disconnected(entry) {
                finished.push(key.clone());
            }
        }
        for key in finished {
            self.children.remove(&key);
        }
    }
}

impl Drop for ProcessManager {
    fn drop(&mut self) {
        for (_, mut entry) in std::mem::take(&mut self.children) {
            if let Some(mut child) = entry.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            cfg_kill_adopted(&mut entry);
            cfg_wait_adopted(&mut entry);
        }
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
