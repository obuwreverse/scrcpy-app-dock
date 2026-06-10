use crate::models::SmsMessage;
use chrono::Utc;
use std::collections::VecDeque;
use uuid::Uuid;

pub fn is_probable_sms_source(app_label: Option<&str>) -> bool {
    let Some(source) = app_label.map(str::trim).filter(|source| !source.is_empty()) else {
        return false;
    };
    let source = source.to_ascii_lowercase();

    source.contains(".mms")
        || source.contains(".sms")
        || source.contains("messaging")
        || source == "mms"
        || source == "sms"
        || source == "短信"
        || source == "信息"
}

#[derive(Default)]
pub struct NotificationStore {
    messages: VecDeque<SmsMessage>,
}

impl NotificationStore {
    pub fn push(
        &mut self,
        device_serial: String,
        app_label: Option<String>,
        body: String,
    ) -> SmsMessage {
        let message = SmsMessage {
            id: Uuid::new_v4().to_string(),
            device_serial,
            app_label,
            body,
            received_at: Utc::now(),
        };

        self.messages.push_back(message.clone());
        if self.messages.len() > 20 {
            self.messages.pop_front();
        }
        message
    }

    pub fn push_if_new(
        &mut self,
        device_serial: String,
        app_label: Option<String>,
        body: String,
    ) -> Option<SmsMessage> {
        let exists = self.messages.iter().any(|message| {
            message.device_serial == device_serial
                && message.app_label == app_label
                && message.body == body
        });

        if exists {
            None
        } else {
            Some(self.push(device_serial, app_label, body))
        }
    }

    pub fn list(&self) -> Vec<SmsMessage> {
        self.messages.iter().rev().cloned().collect()
    }

    pub fn clear(&mut self) {
        self.messages.clear();
    }
}
