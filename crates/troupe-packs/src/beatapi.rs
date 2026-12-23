//! BeatAPI adapter: Meta Muse Video 2 (muse-video-2) at $0.01/s with native
//! synced audio, submitted through BeatAPI's async task API.
//!
//! Contract (docs.beatapi.io / the official starter kit):
//! - POST {base}/v1/videos/tasks  { model: "muse-video-2", prompt, duration 4..30,
//!   aspect_ratio, resolution: "720p", reference_images: [public https URLs] }  -> data.id
//! - GET  {base}/v1/tasks/{id}    -> data.status ("succeeded"|"failed"|...), data.output.url
//! - POST {base}/v1/files         multipart "file" -> data.url   (local images must be
//!   uploaded first: reference_images only accepts public https URLs)
//! - Auth: `Authorization: Bearer $BEATAPI_API_KEY`; base defaults to
//!   https://api.beatapi.io and can be overridden with BEATAPI_BASE_URL.
//!
//! The bearer token is only sent to the configured BeatAPI origin.

use serde_json::{json, Value};

use troupe_core::{Ctx, Result, TroupeError};

pub const DEFAULT_BASE: &str = "https://api.beatapi.io";
pub const VIDEO_MODEL: &str = "muse-video-2";
pub const VIDEO_MIN_DURATION: i64 = 4;
pub const VIDEO_MAX_DURATION: i64 = 30;
pub const VIDEO_RATE_PER_SEC_USD: f64 = 0.01;

fn base_url() -> String {
    let b = std::env::var("BEATAPI_BASE_URL").unwrap_or_default();
    let b = if b.trim().is_empty() { DEFAULT_BASE.to_string() } else { b.trim().trim_end_matches('/').to_string() };
    b
}

/// The configured `talking_anchor.endpoint` from providers.json, when set —
/// the config key is honoured, not decorative. Env var still wins.
fn base_url_for(ctx: &Ctx) -> String {
    if let Ok(b) = std::env::var("BEATAPI_BASE_URL") {
        if !b.trim().is_empty() {
            return b.trim().trim_end_matches('/').to_string();
        }
    }
    if let Some(b) = ctx.settings.beatapi_base_url.as_deref() {
        if !b.trim().is_empty() {
            return b.trim().trim_end_matches('/').to_string();
        }
    }
    // A key saved from the app lives in an owner-only file under the troupe home.
    if let Ok(text) = std::fs::read_to_string(ctx.paths.root.join("beatapi.env")) {
        if let Some(ep) = text.lines().find_map(|l| l.strip_prefix("BEATAPI_ENDPOINT=")) {
            if !ep.trim().is_empty() {
                return ep.trim().trim_end_matches('/').to_string();
            }
        }
    }
    if let Ok(cfg) = crate::pack::providers(ctx) {
        if let Some(ep) = cfg.pointer("/talking_anchor/endpoint").and_then(Value::as_str) {
            if !ep.trim().is_empty() {
                return ep.trim().trim_end_matches('/').to_string();
            }
        }
    }
    base_url()
}

fn api_key() -> Result<String> {
    match std::env::var("BEATAPI_API_KEY") {
        Ok(k) if !k.trim().is_empty() => Ok(k.trim().to_string()),
        _ => read_stored_key().ok_or_else(|| TroupeError::invalid("BEATAPI_API_KEY is not set; set it to use BeatAPI Muse Video 2, or set config/providers.json talking_anchor.provider to openrouter")),
    }
}

/// Read the key saved from the app (provider.configure role=beatapi_api_key)
/// or a `beatapi.env` beside the current directory / troupe home.
fn read_stored_key() -> Option<String> {
    let mut candidates = Vec::new();
    if let Ok(dir) = std::env::var("TROUPE_HOME") {
        candidates.push(std::path::PathBuf::from(dir).join("beatapi.env"));
    }
    if let Some(proj) = dirs_dir() {
        candidates.push(proj.join("beatapi.env"));
    }
    candidates.dedup();
    for c in candidates {
        if let Ok(text) = std::fs::read_to_string(&c) {
            if let Some(k) = text.lines().find_map(|l| l.strip_prefix("BEATAPI_API_KEY=")) {
                if !k.trim().is_empty() {
                    return Some(k.trim().to_string());
                }
            }
        }
    }
    None
}

fn dirs_dir() -> Option<std::path::PathBuf> {
    let p = troupe_core::Paths::discover().ok()?;
    Some(p.root.clone())
}

/// Whether a BeatAPI key is configured.
pub fn available() -> bool {
    std::env::var("BEATAPI_API_KEY").map(|v| !v.trim().is_empty()).unwrap_or(false) || read_stored_key().is_some()
}

fn request_json(ctx: &Ctx, method: &str, path: &str, body: Option<&Value>, idem: Option<&str>) -> Result<Value> {
    let key = api_key()?;
    let url = format!("{}{}", base_url_for(ctx), path);
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(20))
        .timeout_read(std::time::Duration::from_secs(120))
        .timeout_write(std::time::Duration::from_secs(120))
        .build();
    let mut req = match method {
        "GET" => agent.get(&url),
        "POST" => agent.post(&url),
        _ => return Err(TroupeError::internal(format!("unsupported method {method}"))),
    };
    req = req.set("Authorization", &format!("Bearer {key}")).set("Accept", "application/json");
    if body.is_some() {
        req = req.set("Content-Type", "application/json");
    }
    if let Some(k) = idem {
        req = req.set("Idempotency-Key", k);
    }
    let resp = match body {
        Some(b) => req.send_bytes(&serde_json::to_vec(b).unwrap_or_default()),
        None => req.call(),
    };
    let _ = ctx;
    match resp {
        Ok(r) => {
            let text = r.into_string().map_err(|e| TroupeError::provider(format!("BeatAPI response read failed: {e}")))?;
            serde_json::from_str::<Value>(&text).map_err(|e| TroupeError::provider(format!("BeatAPI returned non-JSON: {e}: {}", text.chars().take(200).collect::<String>())))
        }
        Err(ureq::Error::Status(code, r)) => {
            let text = r.into_string().unwrap_or_default();
            let v: Value = serde_json::from_str(&text).unwrap_or(json!({}));
            let code_s = v.pointer("/error/code").and_then(Value::as_str).unwrap_or("").to_string();
            let msg = v.pointer("/error/message").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| text.chars().take(200).collect());
            Err(TroupeError::provider(format!("BeatAPI {code} {code_s}: {msg}")))
        }
        Err(e) => Err(TroupeError::provider(format!("BeatAPI request failed: {e}"))),
    }
}

/// Upload one local image (<= 40 MB) to POST {base}/v1/files; returns its public URL.
pub fn upload_file(ctx: &Ctx, path: &str) -> Result<String> {
    let key = api_key()?;
    let p = std::path::Path::new(path);
    let bytes = std::fs::read(p).map_err(|e| TroupeError::invalid(format!("cannot read reference `{path}`: {e}")))?;
    if bytes.is_empty() {
        return Err(TroupeError::invalid(format!("reference `{path}` is empty")));
    }
    if bytes.len() > 40 * 1024 * 1024 {
        return Err(TroupeError::invalid(format!("reference `{path}` is larger than 40 MB")));
    }
    let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("image.png").replace('"', "");
    let mime = match p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        _ => "image/png",
    };
    let boundary = format!("----troupeBeatBoundary{}", uuid::Uuid::new_v4().simple());
    let mut body: Vec<u8> = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(format!("Content-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n").as_bytes());
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let url = format!("{}/v1/files", base_url_for(ctx));
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(20))
        .timeout_read(std::time::Duration::from_secs(300))
        .timeout_write(std::time::Duration::from_secs(300))
        .build();
    let resp = agent
        .post(&url)
        .set("Authorization", &format!("Bearer {key}"))
        .set("Accept", "application/json")
        .set("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
        .send_bytes(&body);
    let _ = ctx;
    match resp {
        Ok(r) => {
            let text = r.into_string().map_err(|e| TroupeError::provider(format!("BeatAPI upload read failed: {e}")))?;
            let v: Value = serde_json::from_str(&text).map_err(|e| TroupeError::provider(format!("BeatAPI upload returned non-JSON: {e}")))?;
            v.pointer("/data/url").and_then(Value::as_str).map(str::to_string).ok_or_else(|| TroupeError::provider(format!("BeatAPI upload returned no url: {}", text.chars().take(200).collect::<String>())))
        }
        Err(ureq::Error::Status(code, r)) => {
            let text = r.into_string().unwrap_or_default();
            Err(TroupeError::provider(format!("BeatAPI upload {code}: {}", text.chars().take(200).collect::<String>())))
        }
        Err(e) => Err(TroupeError::provider(format!("BeatAPI upload failed: {e}"))),
    }
}

/// A public https URL for a reference: pass https/data? data isn't fetched by
/// BeatAPI, so local files are uploaded; https URLs are passed as-is.
fn public_reference_url(ctx: &Ctx, reference: &str) -> Result<String> {
    if reference.starts_with("https://") {
        return Ok(reference.to_string());
    }
    if reference.starts_with("http://") {
        return Err(TroupeError::invalid("BeatAPI reference_images must be public https URLs; use an https URL or a local file (uploaded automatically)"));
    }
    let path = std::path::PathBuf::from(reference);
    if path.is_file() {
        return upload_file(ctx, &path.display().to_string());
    }
    let path = crate::pack::asset_path(ctx, reference);
    upload_file(ctx, &path.display().to_string())
}

/// Submit a Muse Video 2 task. `reference_images` may be local paths or https URLs.
pub fn create_video(ctx: &Ctx, prompt: &str, duration: i64, aspect_ratio: &str, reference_images: &[String], model: &str) -> Result<Value> {
    let dur = duration.clamp(VIDEO_MIN_DURATION, VIDEO_MAX_DURATION);
    // The routed model wins (providers.json / character pack); the built-in
    // Muse Video 2 slug is only the fallback for an empty route.
    let model = if model.trim().is_empty() { VIDEO_MODEL } else { model.trim() };
    let mut body = json!({
        "model": model,
        "prompt": prompt,
        "duration": dur,
        "aspect_ratio": aspect_ratio,
        "resolution": "720p",
    });
    if !reference_images.is_empty() {
        let mut urls = Vec::new();
        for r in reference_images {
            urls.push(public_reference_url(ctx, r)?);
        }
        body["reference_images"] = json!(urls);
    }
    let idem = uuid::Uuid::new_v4().simple().to_string();
    let v = request_json(ctx, "POST", "/v1/videos/tasks", Some(&body), Some(&idem))?;
    let data = v.get("data").cloned().ok_or_else(|| TroupeError::provider(format!("BeatAPI returned no task data: {v}")))?;
    Ok(data)
}

/// Fetch a task's current state: data.status, data.output.url, poll_after_seconds.
pub fn get_task(ctx: &Ctx, id: &str) -> Result<Value> {
    let enc: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let v = request_json(ctx, "GET", &format!("/v1/tasks/{enc}"), None, None)?;
    v.get("data").cloned().ok_or_else(|| TroupeError::provider(format!("BeatAPI returned no task data: {v}")))
}

/// Output URL of a succeeded task (`data.output.url` or `data.output.media[0].url`).
pub fn output_url(task: &Value) -> Option<String> {
    task.pointer("/output/url").and_then(Value::as_str).map(str::to_string).or_else(|| task.pointer("/output/media/0/url").and_then(Value::as_str).map(str::to_string))
}

/// Download the finished video to `dest`.
pub fn download(ctx: &Ctx, url: &str, dest: &std::path::Path) -> Result<u64> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(TroupeError::provider("BeatAPI output URL is not http(s)"));
    }
    let bytes = ctx.http.download(url, None).map_err(TroupeError::provider)?;
    std::fs::write(dest, &bytes).map_err(|e| TroupeError::internal(format!("cannot write {}: {e}", dest.display())))?;
    Ok(bytes.len() as u64)
}

/// Estimate Muse Video 2 cost in USD for a duration.
pub fn estimate_usd(seconds: f64) -> f64 {
    ((seconds * VIDEO_RATE_PER_SEC_USD) * 1e6).round() / 1e6
}

/// Test hook: the model slug the submit body carries for a routed model.
pub fn video_body_model_for_test(routed: &str) -> &str {
    if routed.trim().is_empty() { VIDEO_MODEL } else { routed.trim() }
}

/// Validate the duration for Muse Video 2 (whole seconds 4..30).
pub fn duration_for(seconds: f64) -> i64 {
    (seconds.round() as i64).clamp(VIDEO_MIN_DURATION, VIDEO_MAX_DURATION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_is_clamped_into_the_supported_range() {
        assert_eq!(duration_for(2.0), 4);
        assert_eq!(duration_for(10.0), 10);
        assert_eq!(duration_for(42.0), 30);
    }

    #[test]
    fn estimate_matches_the_published_rate() {
        assert!((estimate_usd(10.0) - 0.10).abs() < 1e-9);
        assert!((estimate_usd(4.0) - 0.04).abs() < 1e-9);
    }

    #[test]
    fn output_url_reads_both_shapes() {
        assert_eq!(output_url(&json!({"output":{"url":"https://x/v.mp4"}})).unwrap(), "https://x/v.mp4");
        assert_eq!(output_url(&json!({"output":{"media":[{"url":"https://x/m.mp4"}]}})).unwrap(), "https://x/m.mp4");
        assert!(output_url(&json!({"status":"running"})).is_none());
    }

    #[test]
    fn the_api_key_error_names_the_variable() {
        // No key is set in tests.
        if !available() {
            let e = api_key().unwrap_err();
            assert!(e.to_string().contains("BEATAPI_API_KEY"), "{e}");
        }
    }
}
