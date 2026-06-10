use crate::error::{AppError, AppResult};
use crate::models::{InputMode, LaunchRequest};
use std::process::Command;

pub struct ScrcpyAdapter {
    scrcpy_path: String,
}

impl ScrcpyAdapter {
    pub fn new(scrcpy_path: String) -> Self {
        Self { scrcpy_path }
    }

    pub fn path(&self) -> &str {
        &self.scrcpy_path
    }

    pub fn check_version(&self) -> AppResult<String> {
        let output = hidden_command(&self.scrcpy_path)
            .arg("--version")
            .output()?;
        if !output.status.success() {
            return Err(AppError::Message(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    pub fn supports_virtual_display(&self) -> AppResult<bool> {
        let output = hidden_command(&self.scrcpy_path).arg("--help").output()?;
        if !output.status.success() {
            return Err(AppError::Message(
                String::from_utf8_lossy(&output.stderr).to_string(),
            ));
        }

        Ok(help_supports_virtual_display(&String::from_utf8_lossy(
            &output.stdout,
        )))
    }

    pub fn build_args(&self, request: &LaunchRequest) -> Vec<String> {
        let mut args = vec![
            "-s".to_string(),
            request.device_serial.clone(),
            "--window-title".to_string(),
            request.title.clone(),
        ];

        let mut display = format!(
            "--new-display={}x{}",
            request.profile.virtual_display.width, request.profile.virtual_display.height
        );
        if let Some(dpi) = request.profile.virtual_display.dpi {
            display.push('/');
            display.push_str(&dpi.to_string());
        }
        args.push(display);
        args.push(format!("--start-app=+{}", request.package_name));

        if let Some(x) = request.profile.window.x {
            args.push("--window-x".to_string());
            args.push(x.to_string());
        }

        if let Some(y) = request.profile.window.y {
            args.push("--window-y".to_string());
            args.push(y.to_string());
        }

        if let Some(width) = request.profile.window.width {
            args.push("--window-width".to_string());
            args.push(width.to_string());
        }

        if let Some(height) = request.profile.window.height {
            args.push("--window-height".to_string());
            args.push(height.to_string());
        }

        if request.profile.audio.enabled {
            let source = request
                .profile
                .audio
                .audio_source
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("playback");
            args.push(format!("--audio-source={source}"));
        } else {
            args.push("--no-audio".to_string());
        }

        if !request.profile.show_system_decorations {
            args.push("--no-vd-system-decorations".to_string());
        }

        if let Some(fps) = request.profile.max_fps {
            args.push("--max-fps".to_string());
            args.push(fps.to_string());
        }

        if let Some(ref codec) = request.profile.video_codec {
            if !codec.is_empty() {
                args.push("--video-codec".to_string());
                args.push(codec.clone());
            }
        }

        if let Some(bit_rate) = request.profile.video_bit_rate {
            args.push(format!("--video-bit-rate={bit_rate}M"));
        }

        if let Some(max_size) = request.profile.max_size {
            args.push(format!("--max-size={max_size}"));
        }

        if let Some(buffer_ms) = request.profile.video_buffer_ms {
            args.push(format!("--video-buffer={buffer_ms}"));
        }

        if request.profile.input.mode == InputMode::Disabled {
            args.push("--no-control".to_string());
        }

        args.extend(request.profile.input.extra_args.clone());
        args.extend(request.profile.extra_scrcpy_args.clone());
        args
    }
}

pub fn help_supports_virtual_display(help: &str) -> bool {
    help.contains("--new-display") && help.contains("--start-app")
}

fn hidden_command(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}
