use crate::config::{AppConfig, ConfigStore};
use crate::notification::NotificationStore;
use crate::process::ProcessManager;
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;

pub struct AppState {
    pub project_dir: PathBuf,
    pub config_store: ConfigStore,
    pub config: Mutex<AppConfig>,
    pub process_manager: Mutex<ProcessManager>,
    pub notification_store: Arc<Mutex<NotificationStore>>,
}

impl AppState {
    pub fn new(project_dir: PathBuf) -> Self {
        let config_store = ConfigStore::new(project_dir.join("app-dock.json"));
        let config = config_store.load().unwrap_or_default();

        // Truncate log file on startup (log panel is ephemeral)
        let log_dir = project_dir.join("logs");
        let _ = std::fs::create_dir_all(&log_dir);
        let _ = std::fs::write(log_dir.join("app.log"), "");

        let mut process_manager = ProcessManager::default();
        process_manager.adopt_orphans();

        Self {
            project_dir,
            config_store,
            config: Mutex::new(config),
            process_manager: Mutex::new(process_manager),
            notification_store: Arc::new(Mutex::new(NotificationStore::default())),
        }
    }
}
