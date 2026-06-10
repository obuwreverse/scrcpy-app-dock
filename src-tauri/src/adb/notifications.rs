/// A parsed ADB notification from `dumpsys notification`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbNotification {
    pub device_serial: String,
    pub app_label: Option<String>,
    pub body: String,
}

/// Parse `dumpsys notification` output into structured notifications.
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

// ── Internal helpers ────────────────────────────────────────────────────────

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
