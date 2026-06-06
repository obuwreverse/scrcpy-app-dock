use crate::models::SmsMessage;
use chrono::Utc;
use uuid::Uuid;

#[derive(Default)]
pub struct NotificationStore {
    messages: Vec<SmsMessage>,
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

        self.messages.push(message.clone());
        if self.messages.len() > 20 {
            self.messages.remove(0);
        }
        message
    }

    pub fn list(&self) -> Vec<SmsMessage> {
        self.messages.iter().rev().cloned().collect()
    }

    pub fn clear(&mut self) {
        self.messages.clear();
    }
}
