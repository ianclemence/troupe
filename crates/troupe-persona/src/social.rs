//! Social publishing providers and their status.
//!
//! Each platform's API needs an access token the user configures in the
//! environment. `social.status` reports which platforms are configured and
//! what is missing; `post` attempts the real API call when configured and
//! returns a clear "not configured" otherwise, so `studio.publish` can record
//! an honest outcome.
//!
//! - **TikTok**: Content Posting API — `POST https://open.tiktokapis.com/v2/post/publish/video/init/`
//!   then upload to the returned `upload_url`, then poll the status. Token:
//!   `TIKTOK_ACCESS_TOKEN`.
//! - **YouTube**: Shorts are a normal upload — `videos.insert` on the Data API
//!   with a resumable upload. Token: `YOUTUBE_ACCESS_TOKEN`.
//! - **Instagram / Reels**: Graph API — create a media container with a public
//!   video URL (`media_type=REELS`), then publish. Token: `IG_ACCESS_TOKEN`
//!   and `IG_USER_ID` (the container needs a public URL, so a local file
//!   cannot be posted directly).

use serde_json::{json, Value};

use troupe_core::{Ctx, Effect, Outcome, Plan, Registry, Result, Tier, TroupeError};

#[derive(Debug, Clone, serde::Serialize)]
pub struct PlatformStatus {
    pub platform: String,
    pub configured: bool,
    pub missing: Vec<String>,
}

/// Which environment variables each platform needs.
pub fn required_vars(platform: &str) -> &'static [&'static str] {
    match platform {
        "tiktok" => &["TIKTOK_ACCESS_TOKEN"],
        "youtube" | "shorts" => &["YOUTUBE_ACCESS_TOKEN"],
        "instagram" | "reels" => &["IG_ACCESS_TOKEN", "IG_USER_ID"],
        _ => &[],
    }
}

pub fn status() -> Vec<PlatformStatus> {
    ["tiktok", "youtube", "instagram"]
        .iter()
        .map(|p| {
            let missing: Vec<String> = required_vars(p)
                .iter()
                .filter(|v| std::env::var_os(v).map(|x| x.is_empty()).unwrap_or(true))
                .map(|v| v.to_string())
                .collect();
            PlatformStatus { platform: p.to_string(), configured: missing.is_empty(), missing }
        })
        .collect()
}

/// A publication attempt's outcome.
#[derive(Debug, Clone, serde::Serialize)]
pub struct PostResult {
    pub platform: String,
    pub posted: bool,
    /// When not posted: why.
    pub detail: String,
    /// The provider's returned id/url when posted.
    pub post_id: Option<String>,
    pub post_url: Option<String>,
}

/// Post a video file. Returns `posted: false` with a reason when the platform
/// is not configured; performs the real call only when it is.
pub fn post(ctx: &Ctx, platform: &str, file: &str, caption: &str) -> Result<PostResult> {
    let platform = platform.to_lowercase();
    let missing: Vec<String> = required_vars(&platform)
        .iter()
        .filter(|v| std::env::var_os(v).map(|x| x.is_empty()).unwrap_or(true))
        .map(|v| v.to_string())
        .collect();
    if !missing.is_empty() {
        return Ok(PostResult {
            platform: platform.clone(),
            posted: false,
            detail: format!("{platform} is not configured (missing: {})", missing.join(", ")),
            post_id: None,
            post_url: None,
        });
    }
    match platform.as_str() {
        "youtube" | "shorts" => post_youtube(ctx, file, caption),
        "tiktok" => post_tiktok(ctx, file, caption),
        "instagram" | "reels" => post_instagram(ctx, file, caption),
        other => Ok(PostResult {
            platform: other.to_string(),
            posted: false,
            detail: format!("no publishing provider for `{other}`"),
            post_id: None,
            post_url: None,
        }),
    }
}

fn token(name: &str) -> Result<String> {
    std::env::var(name).map_err(|_| TroupeError::invalid(format!("{name} is not set")))
}

fn read_file(file: &str) -> Result<Vec<u8>> {
    std::fs::read(file).map_err(|e| TroupeError::invalid(format!("cannot read `{file}`: {e}")))
}

/// TikTok Content Posting API (direct post, video).
fn post_tiktok(ctx: &Ctx, file: &str, caption: &str) -> Result<PostResult> {
    let access = token("TIKTOK_ACCESS_TOKEN")?;
    let bytes = read_file(file)?;
    let size = bytes.len();
    let init = json!({
        "post_info": {"title": caption, "privacy_level": "SELF_ONLY", "disable_comment": false},
        "source_info": {"source": "FILE_UPLOAD", "video_size": size, "chunk_size": size, "total_chunk_count": 1}
    });
    let (_, resp) = ctx
        .http
        .post_json("https://open.tiktokapis.com/v2/post/publish/video/init/", Some(&access), &init)
        .map_err(TroupeError::provider)?;
    let upload_url = resp
        .pointer("/data/upload_url")
        .and_then(Value::as_str)
        .ok_or_else(|| TroupeError::provider(format!("TikTok init returned no upload_url: {resp}")))?;
    let publish_id = resp.pointer("/data/publish_id").and_then(Value::as_str).unwrap_or("").to_string();
    ctx.http
        .put_bytes(upload_url, &bytes, &[("Content-Range", &format!("bytes 0-{}-{size}", size.saturating_sub(1)))], &[("Content-Type", "video/mp4")])
        .map_err(TroupeError::provider)?;
    Ok(PostResult {
        platform: "tiktok".into(),
        posted: true,
        detail: "uploaded via TikTok Content Posting API".into(),
        post_id: Some(publish_id),
        post_url: None,
    })
}

/// YouTube Data API resumable upload (Shorts are regular uploads).
fn post_youtube(ctx: &Ctx, file: &str, caption: &str) -> Result<PostResult> {
    let access = token("YOUTUBE_ACCESS_TOKEN")?;
    let bytes = read_file(file)?;
    let meta = json!({
        "snippet": {"title": caption.chars().take(100).collect::<String>(), "description": caption, "categoryId": "22"},
        "status": {"privacyStatus": "private", "selfDeclaredMadeForKids": false}
    });
    let start_url = "https://www.googleapis.com/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status";
    let (_, resp) = ctx
        .http
        .post_json_headers_capture(start_url, &access, &[("X-Upload-Content-Type", "video/mp4"), ("X-Upload-Content-Length", &bytes.len().to_string())], &meta)
        .map_err(TroupeError::provider)?;
    let location = resp
        .get("location")
        .and_then(Value::as_str)
        .ok_or_else(|| TroupeError::provider("YouTube start returned no upload location"))?;
    // The resumable session expects the media bytes themselves in this PUT.
    // (Sending JSON null here uploaded nothing while reporting success.)
    let (_, done) = ctx
        .http
        .put_bytes_json(location, Some(&access), &bytes, "video/mp4")
        .map_err(TroupeError::provider)?;
    let id = done.get("id").and_then(Value::as_str).map(str::to_string);
    if id.is_none() {
        return Err(TroupeError::provider(format!("YouTube upload finished without a video id: {done}")));
    }
    Ok(PostResult {
        platform: "youtube".into(),
        posted: true,
        detail: "uploaded via YouTube Data API".into(),
        post_url: id.as_ref().map(|i| format!("https://youtu.be/{i}")),
        post_id: id,
    })
}

/// Instagram Reels via the Graph API (requires a public video URL).
fn post_instagram(ctx: &Ctx, file: &str, caption: &str) -> Result<PostResult> {
    let access = token("IG_ACCESS_TOKEN")?;
    let user = token("IG_USER_ID")?;
    // A local file cannot be fetched by Meta; require a public URL.
    let public_url = std::env::var("IG_VIDEO_URL").ok().filter(|s| s.starts_with("https://"));
    let Some(video_url) = public_url else {
        return Ok(PostResult {
            platform: "instagram".into(),
            posted: false,
            detail: format!("Instagram needs a public https video URL (`IG_VIDEO_URL`); set it for `{file}`"),
            post_id: None,
            post_url: None,
        });
    };
    let url = format!(
        "https://graph.facebook.com/v21.0/{}/media?media_type=REELS&video_url={}&caption={}&access_token={}",
        url_encode(&user),
        url_encode(&video_url),
        url_encode(caption),
        url_encode(&access)
    );
    let (_, created) = ctx.http.post_json(&url, None, &json!({})).map_err(TroupeError::provider)?;
    let creation = created.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    if creation.is_empty() {
        return Err(TroupeError::provider(format!("Instagram container creation returned no id: {created}")));
    }
    // A container must finish processing before it can be published; poll
    // its status instead of publishing immediately (which Meta rejects).
    let status_url = format!(
        "https://graph.facebook.com/v21.0/{}?fields=status_code&access_token={}",
        url_encode(&creation),
        url_encode(&access)
    );
    let mut finished = false;
    for _ in 0..12 {
        let (_, st) = ctx.http.get(&status_url, None).map_err(TroupeError::provider)?;
        match st.get("status_code").and_then(Value::as_str).unwrap_or("") {
            "FINISHED" => {
                finished = true;
                break;
            }
            "ERROR" => {
                return Ok(PostResult {
                    platform: "instagram".into(),
                    posted: false,
                    detail: format!("Instagram container {creation} failed processing: {st}"),
                    post_id: Some(creation),
                    post_url: None,
                });
            }
            _ => std::thread::sleep(std::time::Duration::from_secs(5)),
        }
    }
    if !finished {
        return Ok(PostResult {
            platform: "instagram".into(),
            posted: false,
            detail: format!("Instagram container {creation} was not ready after polling; publish it later once processing finishes"),
            post_id: Some(creation),
            post_url: None,
        });
    }
    let publish = format!(
        "https://graph.facebook.com/v21.0/{}/media_publish?creation_id={}&access_token={}",
        url_encode(&user),
        url_encode(&creation),
        url_encode(&access)
    );
    let (_, done) = ctx.http.post_json(&publish, None, &json!({})).map_err(TroupeError::provider)?;
    let id = done.get("id").and_then(Value::as_str).map(str::to_string);
    Ok(PostResult {
        platform: "instagram".into(),
        posted: true,
        detail: "published as a Reel via the Graph API".into(),
        post_url: None,
        post_id: id,
    })
}

/// Percent-encode a query value (everything except unreserved characters).
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<troupe_core::capability::Empty>("social.status", "Show which platforms are configured for publishing")
        .description("Lists the publishing platforms and whether each has the credentials it needs (which environment variables are missing).")
        .group("social")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("Report social publishing status")),
            |_, _| Ok(Outcome::with_data("publishing status", json!({"platforms": status()}))),
        )?;
    Ok(())
}
