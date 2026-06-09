use chrono::Utc;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, Write};
use std::path::Path;

pub fn append_log(project_dir: &Path, message: &str) {
    let log_dir = project_dir.join("logs");
    if fs::create_dir_all(&log_dir).is_err() {
        return;
    }

    let path = log_dir.join("app.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{} {}", Utc::now().format("%Y-%m-%d %H:%M:%S"), message);
    }
}

/// Read the last `max_lines` log entries, newest first.
pub fn read_recent_logs(project_dir: &Path, max_lines: usize) -> Vec<String> {
    let path = project_dir.join("logs").join("app.log");
    let file = match fs::File::open(&path) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    let reader = std::io::BufReader::new(file);
    let mut lines: Vec<String> = reader
        .lines()
        .filter_map(|l| l.ok())
        .collect();
    lines.reverse();
    lines.truncate(max_lines);
    lines.reverse();
    lines
}
