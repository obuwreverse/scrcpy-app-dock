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
    window: RunningWindow,
}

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

    pub fn launch(
        &mut self,
        adapter: &ScrcpyAdapter,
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

        let args = adapter.build_args(&request);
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

        let child = Command::new(adapter.path())
            .args(args)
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
                window: window.clone(),
            },
        );

        Ok(window)
    }

    pub fn close(&mut self, id: &str) -> AppResult<()> {
        let key = self
            .children
            .iter()
            .find_map(|(key, entry)| (entry.window.id == id).then(|| key.clone()))
            .ok_or_else(|| AppError::Message(format!("running window not found: {id}")))?;

        if let Some(mut entry) = self.children.remove(&key) {
            let Some(mut child) = entry.child.take() else {
                return Ok(());
            };
            let _ = child.kill();
            let _ = child.wait();
        }

        Ok(())
    }

    pub fn close_all(&mut self) {
        for (_, mut entry) in std::mem::take(&mut self.children) {
            if let Some(mut child) = entry.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    fn refresh_exited(&mut self) {
        for entry in self.children.values_mut() {
            let Some(child) = entry.child.as_mut() else {
                continue;
            };

            match child.try_wait() {
                Ok(Some(status)) => {
                    entry.window.state = if status.success() {
                        RunningWindowState::Exited
                    } else {
                        RunningWindowState::Failed
                    };
                    entry.child = None;
                }
                Ok(None) => {}
                Err(_) => {
                    entry.window.state = RunningWindowState::Failed;
                    entry.child = None;
                }
            }
        }
    }
}
