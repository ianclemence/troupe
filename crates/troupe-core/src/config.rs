//! Settings, layered: defaults, then the settings file, then the environment.

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// OpenRouter API key. Read from `OPENROUTER_API_KEY` when unset.
    pub openrouter_api_key: Option<String>,
    /// Base URL for the OpenRouter API. `OPENROUTER_API_ORIGIN` overrides.
    pub openrouter_origin: String,
    /// Default text model for scripts, captions and copy.
    pub text_model: String,
    /// Default image model.
    pub image_model: String,
    /// Default video model.
    pub video_model: String,
    /// Default speech model.
    pub speech_model: String,
    /// Default speech voice.
    pub speech_voice: String,
    /// Hard cap on total estimated/actual spend in USD, or 0 for no cap.
    pub budget_cap_usd: f64,
    /// Per-action approval threshold in USD: anything at or above this needs a human.
    pub approval_threshold_usd: f64,
    /// Directory where generated media is written.
    pub output_dir: Option<String>,
    /// Whether to run `ffmpeg` when assembling clips.
    pub use_ffmpeg: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            openrouter_api_key: None,
            openrouter_origin: "https://openrouter.ai".into(),
            text_model: "openai/gpt-4o-mini".into(),
            image_model: "bytedance-seed/seedream-4.5".into(),
            video_model: "bytedance/seedance-2.0".into(),
            speech_model: "elevenlabs/eleven-v3".into(),
            speech_voice: "sarah".into(),
            budget_cap_usd: 10.0,
            approval_threshold_usd: 0.0,
            output_dir: None,
            use_ffmpeg: false,
        }
    }
}

impl Settings {
    /// Load: defaults, then the file, then the environment.
    pub fn load(file: &Path) -> Self {
        let mut s = Self::default();
        if let Ok(text) = std::fs::read_to_string(file) {
            if let Ok(parsed) = toml::from_str::<Settings>(&text) {
                s = parsed;
            }
        }
        if let Ok(v) = std::env::var("OPENROUTER_API_KEY") {
            if !v.is_empty() {
                s.openrouter_api_key = Some(v);
            }
        }
        if let Ok(v) = std::env::var("OPENROUTER_API_ORIGIN") {
            if matches!(v.as_str(), "https://openrouter.ai" | "https://eu.openrouter.ai" | "https://us.openrouter.ai") {
                s.openrouter_origin = v;
            }
        }
        if let Ok(v) = std::env::var("TROUPE_VIDEO_MODEL") {
            if !v.is_empty() {
                s.video_model = v;
            }
        }
        if let Ok(v) = std::env::var("TROUPE_IMAGE_MODEL") {
            if !v.is_empty() {
                s.image_model = v;
            }
        }
        if let Ok(v) = std::env::var("TROUPE_BUDGET_CAP_USD") {
            if let Ok(f) = v.parse() {
                s.budget_cap_usd = f;
            }
        }
        s
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self).unwrap_or_default();
        std::fs::write(file, text)
    }

    pub fn api_key(&self) -> Option<&str> {
        self.openrouter_api_key.as_deref()
    }
}
