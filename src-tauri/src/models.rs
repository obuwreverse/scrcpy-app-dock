use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    pub adb: RuntimeCheck,
    pub scrcpy: RuntimeCheck,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeCheck {
    pub path: String,
    pub available: bool,
    pub version: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub serial: String,
    pub display_name: String,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub display: Option<DeviceDisplay>,
    pub state: DeviceState,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDisplay {
    pub width: u32,
    pub height: u32,
    pub dpi: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DeviceState {
    Connected,
    Offline,
    Unauthorized,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppEntry {
    pub device_serial: String,
    pub canonical_serial: String,
    pub label: String,
    pub alias: Option<String>,
    pub package_name: String,
    pub activity_name: String,
    pub favorite: bool,
    pub icon_cache_path: Option<String>,
    pub launch_defaults: LaunchProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchProfile {
    pub virtual_display: VirtualDisplayDefaults,
    pub window: WindowDefaults,
    pub input: InputDefaults,
    pub audio: AudioDefaults,
    pub show_system_decorations: bool,
    pub max_fps: Option<u32>,
    pub video_codec: Option<String>,
    /// Bit rate in Mbit/s for `--video-bit-rate`. `None` means use scrcpy's default (8M).
    pub video_bit_rate: Option<u32>,
    /// Max encoding dimension for `--max-size`. `None` means encode at full virtual-display resolution.
    pub max_size: Option<u32>,
    /// Jitter buffer in ms for `--video-buffer`. `None` means no buffer (0ms).
    pub video_buffer_ms: Option<u32>,
    pub extra_scrcpy_args: Vec<String>,
}

impl Default for LaunchProfile {
    fn default() -> Self {
        Self {
            virtual_display: VirtualDisplayDefaults::default(),
            window: WindowDefaults::default(),
            input: InputDefaults::default(),
            audio: AudioDefaults::default(),
            show_system_decorations: true,
            max_fps: None,
            video_codec: None,
            video_bit_rate: None,
            max_size: None,
            video_buffer_ms: None,
            extra_scrcpy_args: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VirtualDisplayDefaults {
    pub width: u32,
    pub height: u32,
    pub dpi: Option<u32>,
}

impl Default for VirtualDisplayDefaults {
    fn default() -> Self {
        Self {
            width: 1080,
            height: 2400,
            dpi: Some(420),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WindowDefaults {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl Default for WindowDefaults {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            width: Some(420),
            height: Some(900),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InputDefaults {
    pub mode: InputMode,
    pub extra_args: Vec<String>,
}

impl Default for InputDefaults {
    fn default() -> Self {
        Self {
            mode: InputMode::Default,
            extra_args: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum InputMode {
    Default,
    Disabled,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AudioDefaults {
    pub enabled: bool,
    /// Audio source for scrcpy `--audio-source`. `None` means use the default
    /// `playback` (capture only this app's audio, not the whole device output).
    /// Set to `"output"` for the global device output (single-instance only).
    pub audio_source: Option<String>,
}

impl Default for AudioDefaults {
    fn default() -> Self {
        Self {
            enabled: true,
            audio_source: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRequest {
    pub device_serial: String,
    pub package_name: String,
    pub activity_name: String,
    pub title: String,
    pub profile: LaunchProfile,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunningWindow {
    pub id: String,
    pub device_serial: String,
    pub device_display_name: String,
    pub package_name: String,
    pub activity_name: String,
    pub title: String,
    pub pid: u32,
    pub started_at: DateTime<Utc>,
    pub profile: LaunchProfile,
    pub state: RunningWindowState,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RunningWindowState {
    Starting,
    Running,
    Exited,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BatteryInfo {
    pub level: u32,
    pub charging: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SmsMessage {
    pub id: String,
    pub device_serial: String,
    pub app_label: Option<String>,
    pub body: String,
    pub received_at: DateTime<Utc>,
}
