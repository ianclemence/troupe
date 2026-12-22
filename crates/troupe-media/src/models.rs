//! Model metadata: the parameters each video model accepts and how to price it.
//!
//! The values are the ones OpenRouter publishes on `GET /api/v1/videos/models`
//! and in each provider's own docs. They are a *hint* for validation and cost
//! estimation; the authoritative charge is `usage.cost` in the poll response,
//! and the authoritative parameter check is OpenRouter's own 400.

use serde_json::{json, Value};

/// A video model's advertised constraints.
pub struct VideoModel {
    pub id: &'static str,
    pub durations: &'static [i64],
    pub resolutions: &'static [&'static str],
    pub aspect_ratios: &'static [&'static str],
    pub frame_images: &'static [&'static str],
    pub generate_audio: bool,
    pub required_inputs: &'static [&'static str],
}

/// The models troupe knows about by default. Lookup is by exact slug; a slug
/// not listed is still accepted (OpenRouter validates it), this table only
/// enables pre-flight checks and the price estimate.
pub const VIDEO_MODELS: &[VideoModel] = &[
    VideoModel {
        id: "bytedance/seedance-2.0",
        durations: &[4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        resolutions: &["480p", "720p", "1080p", "4K"],
        aspect_ratios: &["1:1", "3:4", "9:16", "4:3", "16:9", "21:9", "9:21"],
        frame_images: &["first_frame", "last_frame"],
        generate_audio: true,
        required_inputs: &["text"],
    },
    VideoModel {
        id: "bytedance/seedance-2.0-fast",
        durations: &[4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        resolutions: &["480p", "720p"],
        aspect_ratios: &["1:1", "3:4", "9:16", "4:3", "16:9", "21:9", "9:21"],
        frame_images: &["first_frame", "last_frame"],
        generate_audio: true,
        required_inputs: &["text"],
    },
    VideoModel {
        id: "bytedance/seedance-2.5",
        durations: &[4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30],
        resolutions: &["480p", "720p", "1080p"],
        aspect_ratios: &["16:9", "4:3", "1:1", "3:4", "9:16", "21:9"],
        frame_images: &["first_frame", "last_frame"],
        generate_audio: true,
        required_inputs: &["text"],
    },
    VideoModel {
        id: "google/veo-3.1",
        durations: &[4, 6, 8],
        resolutions: &["720p", "1080p", "4K"],
        aspect_ratios: &["16:9", "9:16"],
        frame_images: &["first_frame", "last_frame"],
        generate_audio: true,
        required_inputs: &["text"],
    },
    VideoModel {
        id: "google/veo-3.1-fast",
        durations: &[4, 6, 8],
        resolutions: &["720p", "1080p", "4K"],
        aspect_ratios: &["16:9", "9:16"],
        frame_images: &["first_frame", "last_frame"],
        generate_audio: true,
        required_inputs: &["text"],
    },
    VideoModel {
        id: "google/veo-3.1-lite",
        durations: &[4, 6, 8],
        resolutions: &["720p", "1080p"],
        aspect_ratios: &["16:9", "9:16"],
        frame_images: &["first_frame", "last_frame"],
        generate_audio: true,
        required_inputs: &["text"],
    },
    VideoModel {
        id: "minimax/hailuo-3",
        durations: &[5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        resolutions: &["2K"],
        aspect_ratios: &["21:9", "16:9", "4:3", "1:1", "3:4", "9:16"],
        frame_images: &["first_frame"],
        generate_audio: true,
        required_inputs: &["text"],
    },
    VideoModel {
        id: "minimax/hailuo-3-max",
        durations: &[5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        resolutions: &["480p", "768p"],
        aspect_ratios: &["21:9", "16:9", "4:3", "1:1", "3:4", "9:16"],
        frame_images: &["first_frame"],
        generate_audio: true,
        required_inputs: &["text"],
    },
    VideoModel {
        id: "x-ai/grok-imagine-video-1.5",
        durations: &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        resolutions: &["480p", "720p", "1080p"],
        aspect_ratios: &["16:9", "9:16", "1:1", "4:3", "3:4", "3:2", "2:3", "21:9", "5:2"],
        frame_images: &["first_frame"],
        generate_audio: false,
        required_inputs: &["text"],
    },
    VideoModel {
        id: "alibaba/wan-3.0",
        durations: &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30],
        resolutions: &["480p", "720p", "1080p"],
        aspect_ratios: &["16:9", "4:3", "1:1", "3:4", "9:16", "21:9"],
        frame_images: &["first_frame", "last_frame"],
        generate_audio: true,
        required_inputs: &["text"],
    },
    VideoModel {
        id: "kling/kling-3.0",
        durations: &[5, 10],
        resolutions: &["720p", "1080p"],
        aspect_ratios: &["16:9", "9:16", "1:1"],
        frame_images: &["first_frame", "last_frame"],
        generate_audio: true,
        required_inputs: &["text"],
    },
    VideoModel {
        id: "heygen/heygen-avatar-6",
        durations: &[5, 10, 15, 20, 30],
        resolutions: &["1080p", "2K"],
        aspect_ratios: &["16:9", "9:16", "1:1"],
        frame_images: &[],
        generate_audio: true,
        required_inputs: &["image"],
    },
    VideoModel {
        id: "heygen/heygen-video-1",
        durations: &[5, 10, 15, 20, 30],
        resolutions: &["480p", "768p", "1080p", "2K"],
        aspect_ratios: &["21:9", "16:9", "4:3", "1:1", "3:4", "9:16"],
        frame_images: &[],
        generate_audio: true,
        required_inputs: &["text"],
    },
];

pub fn video_model(id: &str) -> Option<&'static VideoModel> {
    VIDEO_MODELS.iter().find(|m| m.id == id)
}

/// Validate a request against the advertised constraints of a known model.
/// Unknown models are accepted because OpenRouter is the authority.
pub fn validate_video(
    model: &str,
    duration: Option<i64>,
    resolution: Option<&str>,
    aspect_ratio: Option<&str>,
    generate_audio: Option<bool>,
) -> Result<(), String> {
    let Some(m) = video_model(model) else {
        return Ok(());
    };
    if let Some(d) = duration {
        if !m.durations.contains(&d) {
            return Err(format!(
                "duration {d}s is not supported by {model}; use one of {:?}",
                m.durations
            ));
        }
    }
    if let Some(r) = resolution {
        if !m.resolutions.contains(&r) {
            return Err(format!(
                "resolution {r} is not supported by {model}; use one of {:?}",
                m.resolutions
            ));
        }
    }
    if let Some(a) = aspect_ratio {
        if !m.aspect_ratios.contains(&a) {
            return Err(format!(
                "aspect_ratio {a} is not supported by {model}; use one of {:?}",
                m.aspect_ratios
            ));
        }
    }
    if generate_audio.is_some() && !m.generate_audio {
        return Err(format!("{model} does not support generate_audio"));
    }
    Ok(())
}

/// A rough price estimate in USD, from the same SKU shapes OpenRouter returns.
/// The real charge is `usage.cost`; this is only so a budget can be checked
/// before spending.
pub fn estimate_video_usd(model: &str, duration: i64, resolution: Option<&str>) -> Option<f64> {
    // Per-second rates observed on OpenRouter's model pages (USD/second).
    // Deliberately conservative; the poll response is the source of truth.
    let per_second = match model {
        "bytedance/seedance-2.0" | "bytedance/seedance-2.0-fast" => 0.10,
        "bytedance/seedance-2.5" | "bytedance/seedance-2.5-flash" => 0.08,
        "google/veo-3.1" => 0.40,
        "google/veo-3.1-fast" | "google/veo-3.1-lite" => 0.20,
        "minimax/hailuo-3" | "minimax/hailuo-3-max" => 0.15,
        "x-ai/grok-imagine-video-1.5" | "x-ai/grok-imagine-video-1.5-lite" => 0.05,
        "alibaba/wan-3.0" => 0.06,
        "kling/kling-3.0" => 0.12,
        "heygen/heygen-avatar-6" | "heygen/heygen-avatar-6-turbo" | "heygen/heygen-video-1" => 0.10,
        _ => return None,
    };
    let mult = match resolution.unwrap_or("720p") {
        "480p" => 0.5,
        "720p" => 1.0,
        "1080p" => 1.5,
        "2K" | "4K" => 3.0,
        _ => 1.0,
    };
    Some(per_second * duration as f64 * mult)
}

/// A rough image price estimate.
pub fn estimate_image_usd(model: &str, n: u32) -> f64 {
    let each = match model {
        m if m.contains("gpt-image") => 0.10,
        m if m.contains("seedream") => 0.05,
        m if m.contains("flux") => 0.05,
        m if m.contains("recraft") => 0.04,
        m if m.contains("gemini") => 0.04,
        _ => 0.05,
    };
    each * n.max(1) as f64
}

/// A rough speech estimate per character.
/// Whether a string looks like a real TTS provider voice id (Kokoro voices
/// like `af_bella`, OpenAI-style names like `alloy`/`sarah`, or a long
/// alphanumeric ElevenLabs id) rather than a pack/persona-local label like
/// `margo_v1`. Shared by media.speech (persona voices) and the packs router.
pub fn is_provider_voice(v: &str) -> bool {
    let v = v.trim();
    if v.is_empty() {
        return false;
    }
    const NAMED: &[&str] = &["alloy", "ash", "coral", "echo", "fable", "onyx", "nova", "sage", "shimmer", "sarah", "verse", "marin", "cedar"];
    if NAMED.contains(&v) {
        return true;
    }
    if let Some((fam, name)) = v.split_once('_') {
        return fam.len() == 2
            && fam.chars().all(|c| c.is_ascii_alphabetic())
            && !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphabetic());
    }
    v.len() >= 16 && v.chars().all(|c| c.is_ascii_alphanumeric())
}

pub fn estimate_speech_usd(text: &str) -> f64 {
    // Many TTS models are priced per character; ~$15 per 1M characters is a
    // middle estimate for the premium ones.
    (text.chars().count() as f64) * 0.000015
}

/// The video-model catalogue as JSON, for the `media.models` capability.
pub fn video_models_json() -> Value {
    json!(VIDEO_MODELS
        .iter()
        .map(|m| {
            json!({
                "id": m.id,
                "durations": m.durations,
                "resolutions": m.resolutions,
                "aspect_ratios": m.aspect_ratios,
                "frame_images": m.frame_images,
                "generate_audio": m.generate_audio,
                "required_inputs": m.required_inputs,
            })
        })
        .collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_video_model_parameters_are_checked() {
        assert!(validate_video("google/veo-3.1", Some(6), Some("1080p"), Some("9:16"), Some(true)).is_ok());
        assert!(validate_video("google/veo-3.1", Some(5), Some("1080p"), Some("9:16"), Some(true)).is_err());
        assert!(validate_video("google/veo-3.1", Some(6), Some("4K"), Some("1:1"), Some(true)).is_err());
        // An unknown model is left to OpenRouter.
        assert!(validate_video("someone/new-model", Some(99), None, None, None).is_ok());
    }

    #[test]
    fn estimates_are_monotonic_and_optional() {
        let short = estimate_video_usd("bytedance/seedance-2.0", 4, Some("720p")).unwrap();
        let long = estimate_video_usd("bytedance/seedance-2.0", 10, Some("720p")).unwrap();
        assert!(long > short);
        assert!(estimate_video_usd("unknown/model", 5, None).is_none());
        assert!(estimate_image_usd("x/seedream-4.5", 2) > 0.0);
    }
}
