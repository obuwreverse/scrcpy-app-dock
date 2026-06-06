use crate::error::{AppError, AppResult};
use crate::models::{LaunchRequest, RunningWindow, RunningWindowState};
use crate::scrcpy::ScrcpyAdapter;
use chrono::Utc;
use std::collections::BTreeMap;
use std::process::{Child, Command, Stdio};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RunningWindowKey {
    device_serial: String,
    package_name: String,
    activity_name: String,
}

impl RunningWindowKey {
    pub fn new(device_serial: &str, package_name: &str, activity_name: &str) -> Self {
        Self {
            device_serial: device_serial.to_string(),
            package_name: package_name.to_string(),
            activity_name: activity_name.to_string(),
        }
    }

    pub fn as_string(&self) -> String {
        format!(
            "{}|{}|{}",
            self.device_serial, self.package_name, self.activity_name
        )
    }
}

struct ManagedChild {
    child: Child,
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
    ) -> AppResult<RunningWindow> {
        self.refresh_exited();
        let key = RunningWindowKey::new(
            &request.device_serial,
            &request.package_name,
            &request.activity_name,
        );

        if let Some(existing) = self.children.get(&key) {
            return Ok(existing.window.clone());
        }

        let args = adapter.build_args(&request);
        let child = Command::new(adapter.path())
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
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
                child,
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
            let _ = entry.child.kill();
            let _ = entry.child.wait();
        }

        Ok(())
    }

    pub fn close_all(&mut self) {
        for (_, mut entry) in std::mem::take(&mut self.children) {
            let _ = entry.child.kill();
            let _ = entry.child.wait();
        }
    }

    fn refresh_exited(&mut self) {
        self.children.retain(|_, entry| match entry.child.try_wait() {
            Ok(Some(_)) => false,
            Ok(None) => true,
            Err(_) => false,
        });
    }
}
