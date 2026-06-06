use crate::notification::NotificationStore;
use crate::config::{AppConfig, ConfigStore};
use crate::process::ProcessManager;
use parking_lot::Mutex;
use std::path::PathBuf;

pub struct AppState {
    pub project_dir: PathBuf,
    pub config_store: ConfigStore,
    pub config: Mutex<AppConfig>,
    pub process_manager: Mutex<ProcessManager>,
    pub notification_store: Mutex<NotificationStore>,
}

impl AppState {
    pub fn new(project_dir: PathBuf) -> Self {
        let config_store = ConfigStore::new(project_dir.join("app-dock.json"));
        let config = config_store.load().unwrap_or_default();

        Self {
            project_dir,
            config_store,
            config: Mutex::new(config),
            process_manager: Mutex::new(ProcessManager::default()),
            notification_store: Mutex::new(NotificationStore::default()),
        }
    }
}
