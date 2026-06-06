use chrono::Utc;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

pub fn append_log(project_dir: &Path, message: &str) {
    let log_dir = project_dir.join("logs");
    if fs::create_dir_all(&log_dir).is_err() {
        return;
    }

    let path = log_dir.join("app.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} {}", Utc::now().to_rfc3339(), message);
    }
}
