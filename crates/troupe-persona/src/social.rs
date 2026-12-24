//! Social publishing: connected accounts, posting, scheduling, and tracking.
//!
//! Accounts are connected in the app (Providers) and stored in an owner-only
//! `social.env` file in the troupe home — the same pattern as the BeatAPI key.
//! Environment variables (`TIKTOK_ACCESS_TOKEN` etc.) still work and take
//! precedence as the default account. `social.status` reports what is
//! connected; `social.post` publishes (or schedules) to one or more accounts
//! with an explicit visibility; `social.tick` posts everything whose time
//! has come. `studio.publish` is the single-reel convenience wrapper and
//! records the same publication assets.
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

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Ctx, Effect, Outcome, Plan, Registry, Result, Tier, TroupeError};

#[derive(Debug, Clone, serde::Serialize)]
pub struct PlatformStatus {
    pub platform: String,
    pub configured: bool,
    pub missing: Vec<String>,
    pub accounts: Vec<Value>,
}

/** One connected social account (a token stored in social.env). */
#[derive(Debug, Clone)]
pub struct Account {
    pub id: String,
    pub platform: String,
    pub label: String,
    pub token: String,
    pub refresh: String,
    pub user_id: String,
    slot: usize,
}

fn env_prefix(platform: &str) -> Option<&'static str> {
    match platform {
        "tiktok" => Some("TIKTOK"),
        "youtube" | "shorts" => Some("YOUTUBE"),
        "instagram" | "reels" => Some("INSTAGRAM"),
        "bluesky" => Some("BLUESKY"),
        _ => None,
    }
}

fn social_env_path(ctx: &Ctx) -> PathBuf {
    ctx.paths.root.join("social.env")
}

fn parse_env_file(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            let (k, v) = l.split_once('=')?;
            Some((k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        })
        .filter(|(k, v)| !k.is_empty() && k.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') && !v.is_empty())
        .collect()
}

/// Every account stored in social.env, in slot order per platform.
pub fn read_accounts(ctx: &Ctx) -> Vec<Account> {
    let Ok(text) = std::fs::read_to_string(social_env_path(ctx)) else { return Vec::new() };
    let kv: std::collections::HashMap<String, String> = parse_env_file(&text).into_iter().collect();
    let mut out = Vec::new();
    for platform in ["tiktok", "youtube", "instagram", "bluesky"] {
        let Some(prefix) = env_prefix(platform) else { continue };
        for slot in 1..=16 {
            let token = kv.get(&format!("{prefix}_{slot}_TOKEN")).cloned().unwrap_or_default();
            if token.is_empty() {
                continue;
            }
            out.push(Account {
                id: format!("{platform}:{slot}"),
                platform: platform.to_string(),
                label: kv.get(&format!("{prefix}_{slot}_LABEL")).filter(|v| !v.is_empty()).cloned().unwrap_or_else(|| default_label(platform)),
                token,
                refresh: kv.get(&format!("{prefix}_{slot}_REFRESH")).cloned().unwrap_or_default(),
                user_id: kv.get(&format!("{prefix}_{slot}_USERID")).cloned().unwrap_or_default(),
                slot,
            });
        }
    }
    out
}

fn default_label(platform: &str) -> String {
    match platform {
        "tiktok" => "TikTok account".into(),
        "youtube" => "YouTube account".into(),
        "instagram" => "Instagram account".into(),
        "bluesky" => "Bluesky account".into(),
        other => format!("{other} account"),
    }
}

fn write_accounts(ctx: &Ctx, accounts: &[Account]) -> Result<()> {
    let mut lines = Vec::new();
    for a in accounts {
        let Some(prefix) = env_prefix(&a.platform) else { continue };
        lines.push(format!("{prefix}_{}_TOKEN={}", a.slot, a.token));
        if !a.label.is_empty() {
            lines.push(format!("{prefix}_{}_LABEL={}", a.slot, a.label.replace('\n', " ")));
        }
        if !a.refresh.is_empty() {
            lines.push(format!("{prefix}_{}_REFRESH={}", a.slot, a.refresh));
        }
        if !a.user_id.is_empty() {
            lines.push(format!("{prefix}_{}_USERID={}", a.slot, a.user_id));
        }
    }
    let path = social_env_path(ctx);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| TroupeError::internal(format!("cannot create {}: {e}", parent.display())))?;
    }
    std::fs::write(&path, lines.join("\n") + "\n").map_err(|e| TroupeError::internal(e.to_string()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn mask_token(t: &str) -> String {
    if t.len() <= 8 {
        "••••".to_string()
    } else {
        format!("{}…{}", &t[..t.len().min(7)], &t[t.len() - 4..])
    }
}

/// The public shape of an account: never the token itself.
pub fn account_public(a: &Account) -> Value {
    json!({
        "id": a.id,
        "platform": a.platform,
        "label": a.label,
        "configured": true,
        "token_hint": mask_token(&a.token),
        "user_id": if a.user_id.is_empty() { Value::Null } else { json!(a.user_id) },
    })
}

/// Environment-variable names for one platform's primary credential.
fn primary_env_var(platform: &str) -> Option<&'static str> {
    match platform {
        "tiktok" => Some("TIKTOK_ACCESS_TOKEN"),
        "youtube" | "shorts" => Some("YOUTUBE_ACCESS_TOKEN"),
        "instagram" | "reels" => Some("IG_ACCESS_TOKEN"),
        "bluesky" => Some("BLUESKY_APP_PASSWORD"),
        _ => None,
    }
}

/// Resolve the credential to post with: an explicit connected account wins,
/// then the environment variable, then the first connected account.
fn resolve_credential(ctx: &Ctx, platform: &str, account_id: Option<&str>) -> std::result::Result<(String, String, String), String> {
    let accounts = read_accounts(ctx);
    if let Some(id) = account_id.filter(|x| !x.is_empty()) {
        return match accounts.iter().find(|a| a.id == id) {
            Some(a) => Ok((a.token.clone(), a.user_id.clone(), a.label.clone())),
            None => Err(format!("no connected {platform} account `{id}`; connect it in Providers")),
        };
    }
    if let Some(var) = primary_env_var(platform) {
        if let Ok(v) = std::env::var(var) {
            if !v.trim().is_empty() {
                let user_id = if platform == "instagram" || platform == "reels" {
                    std::env::var("IG_USER_ID").unwrap_or_default()
                } else if platform == "bluesky" {
                    std::env::var("BLUESKY_HANDLE").unwrap_or_default()
                } else {
                    String::new()
                };
                return Ok((v, user_id, "Environment token".into()));
            }
        }
    }
    if let Some(a) = accounts.iter().find(|a| a.platform == platform) {
        return Ok((a.token.clone(), a.user_id.clone(), a.label.clone()));
    }
    Err(format!("{platform} is not connected; add its token in Providers (or set {})", primary_env_var(platform).unwrap_or("its env var")))
}

/// Validate + canonicalize a visibility choice for a platform.
pub fn normalize_visibility(platform: &str, v: &str) -> Result<String> {
    let v = v.trim().to_lowercase();
    match platform {
        "tiktok" => match v.as_str() {
            "public" | "public_to_everyone" => Ok("public".into()),
            "friends" | "mutual_follow_friends" => Ok("friends".into()),
            "private" | "self_only" | "self" => Ok("self_only".into()),
            other => Err(TroupeError::invalid(format!("tiktok visibility must be public, friends or private, got `{other}`"))),
        },
        "youtube" | "shorts" => match v.as_str() {
            "public" | "private" | "unlisted" => Ok(v),
            other => Err(TroupeError::invalid(format!("youtube visibility must be public, private or unlisted, got `{other}`"))),
        },
        _ => Ok("public".into()),
    }
}

/// Which environment variables each platform needs.
pub fn required_vars(platform: &str) -> &'static [&'static str] {
    match platform {
        "tiktok" => &["TIKTOK_ACCESS_TOKEN"],
        "youtube" | "shorts" => &["YOUTUBE_ACCESS_TOKEN"],
        "instagram" | "reels" => &["IG_ACCESS_TOKEN", "IG_USER_ID"],
        "bluesky" => &["BLUESKY_HANDLE", "BLUESKY_APP_PASSWORD"],
        _ => &[],
    }
}

pub fn status() -> Vec<PlatformStatus> {
    ["tiktok", "youtube", "instagram", "bluesky"]
        .iter()
        .map(|p| {
            let missing: Vec<String> = required_vars(p)
                .iter()
                .filter(|v| std::env::var_os(v).map(|x| x.is_empty()).unwrap_or(true))
                .map(|v| v.to_string())
                .collect();
            PlatformStatus { platform: p.to_string(), configured: missing.is_empty(), missing, accounts: Vec::new() }
        })
        .collect()
}

/// Status with connected accounts considered: configured when an env token
/// or a stored account covers every required piece.
pub fn status_for(ctx: &Ctx) -> Vec<PlatformStatus> {
    let accounts = read_accounts(ctx);
    ["tiktok", "youtube", "instagram", "bluesky"]
        .iter()
        .map(|p| {
            let mine: Vec<&Account> = accounts.iter().filter(|a| a.platform == *p).collect();
            let mut missing: Vec<String> = Vec::new();
            let has_token = std::env::var(primary_env_var(p).unwrap_or("")).map(|v| !v.trim().is_empty()).unwrap_or(false) || !mine.is_empty();
            if !has_token {
                missing.push(primary_env_var(p).unwrap_or("ACCESS_TOKEN").to_string());
            }
            if *p == "instagram" || *p == "bluesky" {
                let (env_name, label) = if *p == "bluesky" { ("BLUESKY_HANDLE", "BLUESKY_HANDLE") } else { ("IG_USER_ID", "IG_USER_ID") };
                let has_user = std::env::var(env_name).map(|v| !v.trim().is_empty()).unwrap_or(false)
                    || mine.iter().any(|a| !a.user_id.is_empty());
                if !has_user {
                    missing.push(label.into());
                }
            }
            PlatformStatus {
                platform: p.to_string(),
                configured: missing.is_empty(),
                missing,
                accounts: mine.iter().map(|a| account_public(a)).collect(),
            }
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
pub fn post(ctx: &Ctx, platform: &str, file: &str, caption: &str, account_id: Option<&str>, visibility: &str) -> Result<PostResult> {
    let platform = platform.to_lowercase();
    let visibility = normalize_visibility(&platform, visibility)?;
    match resolve_credential(ctx, &platform, account_id) {
        Err(detail) => Ok(PostResult {
            platform: platform.clone(),
            posted: false,
            detail,
            post_id: None,
            post_url: None,
        }),
        Ok((token, user_id, _label)) => match platform.as_str() {
            "youtube" | "shorts" => post_youtube(ctx, &token, file, caption, &visibility),
            "tiktok" => post_tiktok(ctx, &token, file, caption, &visibility),
            "instagram" | "reels" => post_instagram(ctx, &token, &user_id, file, caption),
            "bluesky" => post_bluesky(ctx, &token, &user_id, file, caption),
            other => Ok(PostResult {
                platform: other.to_string(),
                posted: false,
                detail: format!("no publishing provider for `{other}`"),
                post_id: None,
                post_url: None,
            }),
        },
    }
}

/// The rendered file for a run: the render first, then a video asset.
pub fn find_run_media_file(ctx: &Ctx, run_id: &str) -> Result<String> {
    let assets = ctx.store.list_assets_for_run(run_id, 500)?;
    let file = assets
        .iter()
        .filter_map(|x| x.get("path").and_then(Value::as_str).map(|p| (x.get("kind").and_then(Value::as_str).unwrap_or(""), p)))
        .find(|(kind, _)| *kind == "render")
        .or_else(|| {
            assets
                .iter()
                .filter_map(|x| x.get("path").and_then(Value::as_str).map(|p| (x.get("kind").and_then(Value::as_str).unwrap_or(""), p)))
                .find(|(kind, _)| *kind == "video")
        })
        .map(|(_, p)| p.to_string());
    file.ok_or_else(|| TroupeError::invalid(format!("run `{run_id}` has no rendered video to publish; call render.reel first")))
}

fn read_file(file: &str) -> Result<Vec<u8>> {
    std::fs::read(file).map_err(|e| TroupeError::invalid(format!("cannot read `{file}`: {e}")))
}

/// TikTok Content Posting API (direct post, video).
fn post_tiktok(ctx: &Ctx, access: &str, file: &str, caption: &str, visibility: &str) -> Result<PostResult> {
    let bytes = read_file(file)?;
    let size = bytes.len();
    // Creator info says which privacy levels this account may actually use
    // (unaudited apps are restricted to SELF_ONLY); pick the requested one
    // when offered, else PUBLIC_TO_EVERYONE, else the first offered.
    let mut privacy = match visibility {
        "friends" => "MUTUAL_FOLLOW_FRIENDS",
        "self_only" | "private" => "SELF_ONLY",
        _ => "PUBLIC_TO_EVERYONE",
    }
    .to_string();
    let mut creator_username = String::new();
    if let Ok((_, info)) = ctx.http.post_json("https://open.tiktokapis.com/v2/post/publish/creator_info/fetch/", Some(access), &json!({})) {
        creator_username = info.pointer("/data/creator_username").and_then(Value::as_str).unwrap_or("").to_string();
        if let Some(opts) = info.pointer("/data/privacy_level_options").and_then(Value::as_array) {
            let allowed: Vec<&str> = opts.iter().filter_map(Value::as_str).collect();
            if !allowed.is_empty() && !allowed.contains(&privacy.as_str()) {
                privacy = if allowed.contains(&"PUBLIC_TO_EVERYONE") {
                    "PUBLIC_TO_EVERYONE".into()
                } else {
                    allowed[0].to_string()
                };
            }
        }
    }
    let init = json!({
        "post_info": {"title": caption, "privacy_level": privacy.clone(), "disable_comment": false},
        "source_info": {"source": "FILE_UPLOAD", "video_size": size, "chunk_size": size, "total_chunk_count": 1}
    });
    let (_, resp) = ctx
        .http
        .post_json("https://open.tiktokapis.com/v2/post/publish/video/init/", Some(access), &init)
        .map_err(TroupeError::provider)?;
    let upload_url = resp
        .pointer("/data/upload_url")
        .and_then(Value::as_str)
        .ok_or_else(|| TroupeError::provider(format!("TikTok init returned no upload_url: {resp}")))?;
    let publish_id = resp.pointer("/data/publish_id").and_then(Value::as_str).unwrap_or("").to_string();
    ctx.http
        .put_bytes(upload_url, &bytes, &[("Content-Range", &format!("bytes 0-{}-{size}", size.saturating_sub(1)))], &[("Content-Type", "video/mp4")])
        .map_err(TroupeError::provider)?;
    // Poll the publish status briefly to learn the public post URL (best effort:
    // a sandbox/unaudited app lands in the inbox instead, which the caller sees
    // as "uploaded" with the publish id and no URL yet).
    let mut post_url: Option<String> = None;
    for _ in 0..12 {
        let Ok((_, st)) = ctx.http.post_json(
            "https://open.tiktokapis.com/v2/post/publish/status/fetch/",
            Some(access),
            &json!({"publish_id": publish_id}),
        ) else {
            break;
        };
        let status = st.pointer("/data/status").and_then(Value::as_str).unwrap_or("").to_string();
        if status == "PUBLISH_COMPLETE" {
            post_url = st
                .pointer("/data/share_url")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    st.pointer("/data/publicaly_available_post_id")
                        .and_then(Value::as_array)
                        .and_then(|a| a.first())
                        .and_then(Value::as_str)
                        .filter(|id| !id.is_empty())
                        .map(|id| {
                            if creator_username.is_empty() {
                                format!("https://www.tiktok.com/@/video/{id}")
                            } else {
                                format!("https://www.tiktok.com/@{creator_username}/video/{id}")
                            }
                        })
                });
            break;
        }
        if status == "FAILED" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(4));
    }
    Ok(PostResult {
        platform: "tiktok".into(),
        posted: true,
        detail: format!("uploaded via TikTok Content Posting API (privacy: {privacy})"),
        post_id: Some(publish_id),
        post_url,
    })
}

/// Bluesky via AT Protocol: createSession -> uploadBlob -> createRecord with a video embed.
/// The stored credential is an app password; `user_id` carries the handle.
fn post_bluesky(ctx: &Ctx, password: &str, handle: &str, file: &str, caption: &str) -> Result<PostResult> {
    if handle.is_empty() {
        return Ok(PostResult {
            platform: "bluesky".into(),
            posted: false,
            detail: "Bluesky needs the account handle: set BLUESKY_HANDLE or add it when connecting in Providers".into(),
            post_id: None,
            post_url: None,
        });
    }
    let bytes = read_file(file)?;
    let (_, session) = ctx
        .http
        .post_json(
            "https://bsky.social/xrpc/com.atproto.server.createSession",
            None,
            &json!({"identifier": handle, "password": password}),
        )
        .map_err(TroupeError::provider)?;
    let access = session.get("accessJwt").and_then(Value::as_str).unwrap_or("").to_string();
    let did = session.get("did").and_then(Value::as_str).unwrap_or("").to_string();
    if access.is_empty() || did.is_empty() {
        return Err(TroupeError::provider(format!("Bluesky session response had no accessJwt/did: {session}")));
    }
    let (_, uploaded) = ctx
        .http
        .post_raw(
            "https://bsky.social/xrpc/com.atproto.repo.uploadBlob",
            Some(&access),
            &bytes,
            "video/mp4",
        )
        .map_err(TroupeError::provider)?;
    let blob = uploaded.get("blob").cloned().unwrap_or(Value::Null);
    let text: String = caption.chars().take(300).collect();
    let created = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let (_, rec) = ctx
        .http
        .post_json(
            "https://bsky.social/xrpc/com.atproto.repo.createRecord",
            Some(&access),
            &json!({
                "repo": did,
                "collection": "app.bsky.feed.post",
                "record": {
                    "$type": "app.bsky.feed.post",
                    "text": text,
                    "createdAt": created,
                    "embed": {"$type": "app.bsky.video", "video": blob, "aspectRatio": {"width": 9, "height": 16}, "altText": caption},
                },
            }),
        )
        .map_err(TroupeError::provider)?;
    let uri = rec.get("uri").and_then(Value::as_str).unwrap_or("").to_string();
    let rkey = uri.rsplit('/').next().unwrap_or("").to_string();
    let post_url = if rkey.is_empty() || handle.is_empty() {
        None
    } else {
        Some(format!("https://bsky.app/profile/{handle}/post/{rkey}"))
    };
    Ok(PostResult {
        platform: "bluesky".into(),
        posted: true,
        detail: "posted to Bluesky via AT Protocol".into(),
        post_id: Some(uri.clone()),
        post_url,
    })
}

fn post_youtube(ctx: &Ctx, access: &str, file: &str, caption: &str, visibility: &str) -> Result<PostResult> {
    let bytes = read_file(file)?;
    let meta = json!({
        "snippet": {"title": caption.chars().take(100).collect::<String>(), "description": caption, "categoryId": "22"},
        "status": {"privacyStatus": visibility, "selfDeclaredMadeForKids": false}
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
        .put_bytes_json(location, Some(access), &bytes, "video/mp4")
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
fn post_instagram(ctx: &Ctx, access: &str, user: &str, file: &str, caption: &str) -> Result<PostResult> {
    if user.is_empty() {
        return Ok(PostResult {
            platform: "instagram".into(),
            posted: false,
            detail: "Instagram needs its user id: set IG_USER_ID or add it when connecting the account in Providers".into(),
            post_id: None,
            post_url: None,
        });
    }
    // A local file cannot be fetched by Meta; require a public URL.
    let public_url = std::env::var("IG_VIDEO_URL").ok().filter(|s| s.starts_with("https://")).or_else(|| {
        // Optional: a public base URL fronting this troupe server (a tunnel or
        // domain you run). The file path must sit under <home>/outputs/.
        let base = std::env::var("SOCIAL_PUBLIC_BASE_URL").ok().filter(|s| s.starts_with("https://"))?;
        let rel = file.split("/outputs/").nth(1)?;
        let tok = std::env::var("SOCIAL_PUBLIC_BASE_TOKEN").unwrap_or_default();
        Some(if tok.is_empty() {
            format!("{}/{rel}", base.trim_end_matches('/'))
        } else {
            format!("{}/{rel}?token={tok}", base.trim_end_matches('/'))
        })
    });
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

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ConnectArgs {
    /// Platform: `tiktok`, `youtube`, or `instagram`.
    pub platform: String,
    /// A label to tell accounts apart (default: "<Platform> account").
    pub label: Option<String>,
    /// The access token. Stored in the owner-only social.env file, never shown again.
    pub access_token: String,
    /// Optional refresh token, stored for later renewal flows.
    pub refresh_token: Option<String>,
    /// Instagram only: the IG user id for this account.
    pub user_id: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DisconnectArgs {
    /// Account id from social.accounts, e.g. `tiktok:1`.
    pub account_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PostTarget {
    /// Platform: `tiktok`, `youtube`, or `instagram`.
    pub platform: String,
    /// Connected account id (from social.accounts). Default: env token or first connected account.
    pub account_id: Option<String>,
    /// Visibility: `public` (default), `friends`/`private` (TikTok), `private`/`unlisted` (YouTube).
    pub visibility: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PostArgs {
    /// Local video file path to post. Required when `run` is absent.
    pub file: Option<String>,
    /// Several files for a carousel post (Instagram/Bluesky images). Overrides `file`.
    pub files: Option<Vec<String>>,
    /// Reel run id: the rendered file and stored caption are used.
    pub run: Option<String>,
    /// Caption/title. When absent and `run` is given, the run's caption is used.
    pub caption: Option<String>,
    /// One target account (back-compatible single-post shape).
    pub platform: Option<String>,
    pub account_id: Option<String>,
    pub visibility: Option<String>,
    /// Several accounts at once; overrides the single-target fields.
    pub accounts: Option<Vec<PostTarget>>,
    /// RFC 3339 time to post at (e.g. 2026-12-25T09:00:00Z). Future = scheduled; past/absent = now.
    pub schedule_at: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ScheduledListArgs {
    /// Optional status filter: scheduled, posting, posted, failed, cancelled.
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BatchItem {
    /// Local video file path. Required when `run` is absent.
    pub file: Option<String>,
    /// Reel run id whose render/caption to use.
    pub run: Option<String>,
    /// Caption override (default: the run's caption).
    pub caption: Option<String>,
    /// Accounts for this item; overrides the batch-level accounts.
    pub accounts: Option<Vec<PostTarget>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BatchArgs {
    /// The posts to queue (1..=50).
    pub items: Vec<BatchItem>,
    /// Accounts every item posts to (unless an item overrides).
    pub accounts: Vec<PostTarget>,
    /// RFC 3339 first publish time.
    pub schedule_at: String,
    /// Seconds between successive items (spacing a series out).
    pub interval_seconds: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CancelArgs {
    /// The scheduled post id from social.scheduled.
    pub id: String,
}

/// Resolve the targets, file, and caption for one social.post call.
fn resolve_post(ctx: &Ctx, a: &PostArgs) -> Result<(Vec<String>, String, Vec<(String, Option<String>, String)>)> {
    let files: Vec<String> = match (&a.files, &a.file, &a.run) {
        (Some(fs), _, _) if !fs.is_empty() => fs.clone(),
        (_, Some(f), _) => vec![f.clone()],
        (_, None, Some(run)) => vec![find_run_media_file(ctx, run)?],
        _ => return Err(TroupeError::invalid("social.post needs a `file`/`files` or a `run`")),
    };
    let caption = match &a.caption {
        Some(c) => c.clone(),
        None => match &a.run {
            Some(run) => ctx
                .store
                .get_run(run)?
                .and_then(|r| r.meta.get("caption").and_then(Value::as_str).map(str::to_string))
                .unwrap_or_default(),
            None => String::new(),
        },
    };
    let mut targets: Vec<(String, Option<String>, String)> = Vec::new();
    if let Some(list) = &a.accounts {
        for t in list {
            let vis = normalize_visibility(&t.platform.to_lowercase(), t.visibility.as_deref().unwrap_or("public")).unwrap_or_else(|_| "public".to_string());
            targets.push((t.platform.to_lowercase(), t.account_id.clone(), vis));
        }
    }
    if targets.is_empty() {
        let platform = a.platform.clone().unwrap_or_else(|| "tiktok".into()).to_lowercase();
        let vis = normalize_visibility(&platform, a.visibility.as_deref().unwrap_or("public")).unwrap_or_else(|_| "public".to_string());
        targets.push((platform, a.account_id.clone(), vis));
    }
    Ok((files, caption, targets))
}

/// One file/caption pair for a batch schedule item.
fn resolve_item(ctx: &Ctx, file: &Option<String>, run: &Option<String>, caption: &Option<String>) -> Result<(String, String)> {
    let f = match (file, run) {
        (Some(f), _) => f.clone(),
        (None, Some(r)) => find_run_media_file(ctx, r)?,
        (None, None) => return Err(TroupeError::invalid("each scheduled item needs a `file` or a `run`")),
    };
    let c = match caption {
        Some(c) => c.clone(),
        None => match run {
            Some(r) => ctx.store.get_run(r)?.and_then(|row| row.meta.get("caption").and_then(Value::as_str).map(str::to_string)).unwrap_or_default(),
            None => String::new(),
        },
    };
    Ok((f, c))
}

/// Publish one target with one or more files. Multi-file targets go to the
/// carousel implementations (or fail cleanly) before any network call.
fn post_target(ctx: &Ctx, platform: &str, account_id: Option<&str>, files: &[String], caption: &str, visibility: &str) -> Result<PostResult> {
    let platform = platform.to_lowercase();
    if files.len() > 1 && !matches!(platform.as_str(), "instagram" | "reels" | "bluesky") {
        return Ok(PostResult {
            platform: platform.clone(),
            posted: false,
            detail: format!("carousel posts are not supported on {platform}; post one video per post there"),
            post_id: None,
            post_url: None,
        });
    }
    if files.len() > 1 {
        // Resolve first so a missing account fails locally without network.
        let (token, user_id, _label) = match resolve_credential(ctx, &platform, account_id) {
            Ok(v) => v,
            Err(detail) => {
                return Ok(PostResult { platform: platform.clone(), posted: false, detail, post_id: None, post_url: None });
            }
        };
        return if platform == "bluesky" {
            post_bluesky_carousel(ctx, &token, &user_id, files, caption)
        } else {
            post_instagram_carousel(ctx, &token, &user_id, files, caption)
        };
    }
    post(ctx, &platform, &files[0], caption, account_id, visibility)
}

fn public_media_url(ctx: &Ctx, file: &str) -> std::result::Result<String, String> {
    let _ = ctx;
    if file.starts_with("https://") {
        return Ok(file.to_string());
    }
    if let Ok(u) = std::env::var("IG_VIDEO_URL") {
        if u.starts_with("https://") && std::env::var("IG_VIDEO_URL").is_ok() {
            // Single shared URL (legacy single-file behaviour) only applies to
            // carousels when the caller passes URLs directly; see below.
            let _ = u;
        }
    }
    let base = std::env::var("SOCIAL_PUBLIC_BASE_URL").ok().filter(|s| s.starts_with("https://")).ok_or_else(|| {
        "Instagram needs each file at a public https URL: pass https file URLs, or set SOCIAL_PUBLIC_BASE_URL to a public tunnel/domain fronting this troupe server".to_string()
    })?;
    let rel = file.split("/outputs/").nth(1).ok_or_else(|| format!("cannot build a public URL for `{file}` (it must live under outputs/)"))?;
    let tok = std::env::var("SOCIAL_PUBLIC_BASE_TOKEN").unwrap_or_default();
    Ok(if tok.is_empty() {
        format!("{}/{rel}", base.trim_end_matches('/'))
    } else {
        format!("{}/{rel}?token={tok}", base.trim_end_matches('/'))
    })
}

fn post_instagram_carousel(ctx: &Ctx, access: &str, user: &str, files: &[String], caption: &str) -> Result<PostResult> {
    if user.is_empty() {
        return Ok(PostResult {
            platform: "instagram".into(),
            posted: false,
            detail: "Instagram needs its user id: set IG_USER_ID or add it when connecting the account in Providers".into(),
            post_id: None,
            post_url: None,
        });
    }
    let mut child_ids: Vec<String> = Vec::new();
    for f in files {
        let url = match public_media_url(ctx, f) {
            Ok(u) => u,
            Err(detail) => return Ok(PostResult { platform: "instagram".into(), posted: false, detail, post_id: None, post_url: None }),
        };
        let create = format!(
            "https://graph.facebook.com/v21.0/{}/media?media_type=IMAGE&image_url={}&access_token={}",
            url_encode(user),
            url_encode(&url),
            url_encode(access)
        );
        let (_, created) = ctx.http.post_json(&create, None, &json!({})).map_err(TroupeError::provider)?;
        child_ids.push(created.get("id").and_then(Value::as_str).unwrap_or("").to_string());
    }
    if child_ids.iter().any(|c| c.is_empty()) {
        return Err(TroupeError::provider("Instagram carousel child creation returned no id"));
    }
    let create = format!(
        "https://graph.facebook.com/v21.0/{}/media?media_type=CAROUSEL&children={}&caption={}&access_token={}",
        url_encode(user),
        url_encode(&child_ids.join(",")),
        url_encode(caption),
        url_encode(access)
    );
    let (_, created) = ctx.http.post_json(&create, None, &json!({})).map_err(TroupeError::provider)?;
    let creation = created.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    if creation.is_empty() {
        return Err(TroupeError::provider(format!("Instagram carousel container creation returned no id: {created}")));
    }
    // Poll until the container is FINISHED, then publish (same guard as single posts).
    let status_url = format!(
        "https://graph.facebook.com/v21.0/{}?fields=status_code&access_token={}",
        url_encode(&creation),
        url_encode(access)
    );
    let mut finished = false;
    for _ in 0..12 {
        let (_, st) = ctx.http.get(&status_url, None).map_err(TroupeError::provider)?;
        match st.get("status_code").and_then(Value::as_str).unwrap_or("") {
            "FINISHED" => { finished = true; break; }
            "ERROR" => {
                return Ok(PostResult {
                    platform: "instagram".into(),
                    posted: false,
                    detail: format!("Instagram carousel container {creation} failed processing: {st}"),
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
            detail: format!("Instagram carousel {creation} was not ready after polling; publish it later once processing finishes"),
            post_id: Some(creation),
            post_url: None,
        });
    }
    let publish = format!(
        "https://graph.facebook.com/v21.0/{}/media_publish?creation_id={}&access_token={}",
        url_encode(user),
        url_encode(&creation),
        url_encode(access)
    );
    let (_, done) = ctx.http.post_json(&publish, None, &json!({})).map_err(TroupeError::provider)?;
    let id = done.get("id").and_then(Value::as_str).map(str::to_string);
    Ok(PostResult {
        platform: "instagram".into(),
        posted: true,
        detail: format!("published as a {}-image carousel via the Graph API", files.len()),
        post_url: None,
        post_id: id,
    })
}

fn post_bluesky_carousel(ctx: &Ctx, password: &str, handle: &str, files: &[String], caption: &str) -> Result<PostResult> {
    if handle.is_empty() {
        return Ok(PostResult {
            platform: "bluesky".into(),
            posted: false,
            detail: "Bluesky needs the account handle: set BLUESKY_HANDLE or add it when connecting in Providers".into(),
            post_id: None,
            post_url: None,
        });
    }
    if files.len() > 4 {
        return Ok(PostResult {
            platform: "bluesky".into(),
            posted: false,
            detail: format!("Bluesky carousels hold at most 4 images, got {}", files.len()),
            post_id: None,
            post_url: None,
        });
    }
    let (_, session) = ctx
        .http
        .post_json(
            "https://bsky.social/xrpc/com.atproto.server.createSession",
            None,
            &json!({"identifier": handle, "password": password}),
        )
        .map_err(TroupeError::provider)?;
    let access = session.get("accessJwt").and_then(Value::as_str).unwrap_or("").to_string();
    let did = session.get("did").and_then(Value::as_str).unwrap_or("").to_string();
    if access.is_empty() || did.is_empty() {
        return Err(TroupeError::provider(format!("Bluesky session response had no accessJwt/did: {session}")));
    }
    let mut images: Vec<Value> = Vec::new();
    for f in files {
        let mime = match f.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).as_deref() {
            Some("png") => "image/png",
            Some("webp") => "image/webp",
            Some("gif") => "image/gif",
            Some("jpg") | Some("jpeg") => "image/jpeg",
            _ => {
                return Ok(PostResult {
                    platform: "bluesky".into(),
                    posted: false,
                    detail: format!("Bluesky carousels take images (png/jpg/webp/gif); `{f}` is not one"),
                    post_id: None,
                    post_url: None,
                });
            }
        };
        let bytes = read_file(f)?;
        let (_, uploaded) = ctx.http.post_raw("https://bsky.social/xrpc/com.atproto.repo.uploadBlob", Some(&access), &bytes, mime).map_err(TroupeError::provider)?;
        let blob = uploaded.get("blob").cloned().unwrap_or(Value::Null);
        images.push(json!({"alt": caption, "image": blob}));
    }
    let text: String = caption.chars().take(300).collect();
    let created_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let (_, rec) = ctx
        .http
        .post_json(
            "https://bsky.social/xrpc/com.atproto.repo.createRecord",
            Some(&access),
            &json!({
                "repo": did,
                "collection": "app.bsky.feed.post",
                "record": {
                    "$type": "app.bsky.feed.post",
                    "text": text,
                    "createdAt": created_at,
                    "embed": {"$type": "app.bsky.embed.images", "images": images},
                },
            }),
        )
        .map_err(TroupeError::provider)?;
    let uri = rec.get("uri").and_then(Value::as_str).unwrap_or("").to_string();
    let rkey = uri.rsplit('/').next().unwrap_or("").to_string();
    Ok(PostResult {
        platform: "bluesky".into(),
        posted: true,
        detail: format!("posted a {}-image carousel to Bluesky", files.len()),
        post_id: Some(uri.clone()),
        post_url: if rkey.is_empty() { None } else { Some(format!("https://bsky.app/profile/{handle}/post/{rkey}")) },
    })
}

fn parse_schedule(when: &str) -> Result<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(when)
        .map(|d| d.with_timezone(&chrono::Utc))
        .map_err(|_| TroupeError::invalid(format!("schedule_at must be RFC 3339 (e.g. 2026-12-25T09:00:00Z), got `{when}`")))
}

/// Record one finished post attempt (immediate or from the tick).
fn record_publication(ctx: &Ctx, run_id: Option<&str>, platform: &str, account_label: &str, file: &str, caption: &str, visibility: &str, result: &PostResult) {
    let _ = ctx.store.insert_asset(&json!({
        "id": format!("pub_{}", uuid::Uuid::new_v4().simple()),
        "run_id": run_id,
        "kind": "publication",
        "path": file,
        "meta": json!({
            "platform": platform,
            "account": account_label,
            "caption": caption,
            "visibility": visibility,
            "ai_disclosed": true,
            "posted": result.posted,
            "post_id": result.post_id,
            "post_url": result.post_url,
            "detail": result.detail,
        }),
        "created_at": troupe_core::now(),
    }));
}


/// Files for a scheduled row: a JSON array string for carousels, else the single path.
fn row_files(row: &Value) -> Vec<String> {
    let f = row.get("file").and_then(Value::as_str).unwrap_or("");
    if f.starts_with('[') {
        if let Ok(v) = serde_json::from_str::<Vec<String>>(f) {
            if !v.is_empty() {
                return v;
            }
        }
    }
    vec![f.to_string()]
}

use schemars::JsonSchema as _JsonSchemaUnused;
/// Publish one due/retried scheduled row and record the outcome on it.
fn publish_due_row(ctx: &Ctx, row: &Value) -> Value {
    let id = row.get("id").and_then(Value::as_str).unwrap_or("").to_string();
    let platform = row.get("platform").and_then(Value::as_str).unwrap_or("").to_string();
    let label = row.get("account_label").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| platform.clone());
    let files = row_files(row);
    let file = files.first().cloned().unwrap_or_default();
    let caption = row.get("caption").and_then(Value::as_str).unwrap_or("").to_string();
    let visibility = row.get("visibility").and_then(Value::as_str).unwrap_or("public").to_string();
    let account_id = row.get("account_id").and_then(Value::as_str).map(str::to_string);
    let run_id = row.get("run_id").and_then(Value::as_str).map(str::to_string);
    let _ = ctx.store.set_scheduled_post_status(&id, "posting", None, None, None);
    match post_target(ctx, &platform, account_id.as_deref(), &files, &caption, &visibility) {
        Ok(result) if result.posted => {
            let _ = ctx.store.set_scheduled_post_status(&id, "posted", result.post_id.as_deref(), result.post_url.as_deref(), None);
            record_publication(ctx, run_id.as_deref(), &platform, &label, &file, &caption, &visibility, &result);
            json!({"id": id, "platform": platform, "status": "posted", "post_id": result.post_id, "post_url": result.post_url})
        }
        Ok(result) => {
            let _ = ctx.store.set_scheduled_post_status(&id, "failed", result.post_id.as_deref(), result.post_url.as_deref(), Some(&result.detail));
            json!({"id": id, "platform": platform, "status": "failed", "error": result.detail})
        }
        Err(e) => {
            let _ = ctx.store.set_scheduled_post_status(&id, "failed", None, None, Some(&e.to_string()));
            json!({"id": id, "platform": platform, "status": "failed", "error": e.to_string()})
        }
    }
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<troupe_core::capability::Empty>("social.status", "Show which platforms are configured for publishing")
        .description("Lists the publishing platforms, whether each is connected (env token or a stored account), what is missing, and the connected accounts (tokens masked).")
        .group("social")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("Report social publishing status")),
            |ctx, _| Ok(Outcome::with_data("publishing status", json!({"platforms": status_for(ctx)}))),
        )?;

    registry
        .define::<troupe_core::capability::Empty>("social.accounts", "List connected social accounts")
        .description("Lists accounts connected in Providers (id, platform, label, masked token hint) plus whether an env token covers each platform. Tokens are never returned.")
        .group("social")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("List connected accounts")),
            |ctx, _| {
                let accounts: Vec<Value> = read_accounts(ctx).iter().map(account_public).collect();
                Ok(Outcome::with_data(format!("{} account(s) connected", accounts.len()), json!({"accounts": accounts})))
            },
        )?;

    registry
        .define::<ConnectArgs>("social.connect", "Connect a social account with an access token")
        .description("Stores a platform access token in the owner-only social.env file (like the BeatAPI key), so posting works without env vars or restarts. Human-only: an agent cannot attach accounts. Returns the account with its token masked.")
        .group("social")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .human_only()
        .handlers(
            |_, a| Ok(Plan::new(format!("Connect a {} account", a.platform)).step("Store the token in social.env (owner-only file)").step("Never show the token again; only a masked hint")),
            |ctx, a| {
                let platform = a.platform.trim().to_lowercase();
                let Some(prefix) = env_prefix(&platform) else {
                    return Err(TroupeError::invalid(format!("platform must be tiktok, youtube or instagram, got `{}`", a.platform)));
                };
                let _ = prefix;
                if a.access_token.trim().is_empty() {
                    return Err(TroupeError::invalid("access_token is empty"));
                }
                let mut accounts = read_accounts(ctx);
                let slot = accounts.iter().filter(|x| x.platform == platform).map(|x| x.slot).max().unwrap_or(0) + 1;
                if slot > 16 {
                    return Err(TroupeError::invalid(format!("{platform} account limit reached (16 connected accounts)")));
                }
                let acct = Account {
                    id: format!("{platform}:{slot}"),
                    platform: platform.clone(),
                    label: a.label.clone().filter(|l| !l.trim().is_empty()).unwrap_or_else(|| default_label(&platform)),
                    token: a.access_token.trim().to_string(),
                    refresh: a.refresh_token.clone().unwrap_or_default(),
                    user_id: a.user_id.clone().unwrap_or_default(),
                    slot,
                };
                accounts.push(acct.clone());
                write_accounts(ctx, &accounts)?;
                Ok(Outcome::with_data(format!("connected {} account `{}`", platform, acct.label), json!({"account": account_public(&acct)})))
            },
        )?;

    registry
        .define::<DisconnectArgs>("social.disconnect", "Remove a connected social account")
        .description("Deletes a stored account token from social.env. Human-only and destructive-tier: removing the connection immediately stops posts to that account.")
        .group("social")
        .tier(Tier::Destructive)
        .effect(Effect::Write)
        .human_only()
        .handlers(
            |_, a| Ok(Plan::new(format!("Disconnect account {}", a.account_id)).step("Remove its token from social.env")),
            |ctx, a| {
                let mut accounts = read_accounts(ctx);
                let before = accounts.len();
                accounts.retain(|x| x.id != a.account_id);
                if accounts.len() == before {
                    return Err(TroupeError::not_found(format!("no connected account `{}`", a.account_id)));
                }
                write_accounts(ctx, &accounts)?;
                Ok(Outcome::with_data(format!("disconnected {}", a.account_id), json!({"account_id": a.account_id})))
            },
        )?;

    registry
        .define::<PostArgs>("social.post", "Post (or schedule) a video to connected accounts")
        .description("Publishes a local video file — or a reel run's render — to one or more connected accounts, now or at schedule_at (RFC 3339). Visibility is explicit per target (public by default). Human-only and approval-gated like studio.publish; requires an idempotency key so a retry cannot double-post. Scheduling queues the post for social.tick to publish when due.")
        .group("social")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .human_only()
        .idempotent()
        .requires_idempotency_key()
        .handlers(
            |ctx, a| {
                let (files, _caption, targets) = resolve_post(ctx, a)?;
                let file = files.join(", ");
                let when = match &a.schedule_at {
                    Some(w) => {
                        let at = parse_schedule(w)?;
                        if at > chrono::Utc::now() + chrono::Duration::seconds(30) {
                            format!("Schedule {} post(s) for {w}", targets.len())
                        } else {
                            format!("Post {} to {}", file, targets.iter().map(|t| t.0.as_str()).collect::<Vec<_>>().join(", "))
                        }
                    }
                    None => format!("Post {} to {}", file, targets.iter().map(|t| t.0.as_str()).collect::<Vec<_>>().join(", ")),
                };
                Ok(Plan::new(when)
                    .step("Resolve each account's stored token")
                    .step("Upload the video and publish with the chosen visibility")
                    .step("Record the publication on the run (if any)")
                    .requires_approval())
            },
            |ctx, a| {
                let (files, caption, targets) = resolve_post(ctx, a)?;
                let file = files[0].clone();
                let stored_file = if files.len() == 1 { files[0].clone() } else { serde_json::to_string(&files).unwrap_or_else(|_| files[0].clone()) };
                let scheduled_at = a.schedule_at.as_ref().and_then(|w| parse_schedule(w).ok()).filter(|at| *at > chrono::Utc::now() + chrono::Duration::seconds(30));
                let accounts = read_accounts(ctx);
                let mut done: Vec<Value> = Vec::new();
                for (platform, account_id, visibility) in &targets {
                    let label = account_id
                        .as_ref()
                        .and_then(|id| accounts.iter().find(|x| &x.id == id))
                        .map(|x| x.label.clone())
                        .unwrap_or_else(|| platform.clone());
                    if let Some(at) = &scheduled_at {
                        let id = format!("post_{}", uuid::Uuid::new_v4().simple());
                        let row = json!({
                            "id": id, "platform": platform, "account_id": account_id, "account_label": label,
                            "file": stored_file, "caption": caption, "visibility": visibility,
                            "publish_at": at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                            "status": "scheduled", "run_id": a.run,
                        });
                        ctx.store.upsert_scheduled_post(&row)?;
                        done.push(json!({"id": id, "platform": platform, "account": label, "visibility": visibility, "status": "scheduled", "publish_at": row["publish_at"]}));
                    } else {
                        let result = post_target(ctx, platform, account_id.as_deref(), &files, &caption, visibility)?;
                        record_publication(ctx, a.run.as_deref(), platform, &label, &file, &caption, visibility, &result);
                        done.push(json!({"platform": platform, "account": label, "visibility": visibility, "posted": result.posted, "detail": result.detail, "post_id": result.post_id, "post_url": result.post_url}));
                    }
                }
                let posted_n = done.iter().filter(|d| d.get("posted").and_then(Value::as_bool).unwrap_or(false)).count();
                let sched_n = done.iter().filter(|d| d.get("status").and_then(Value::as_str) == Some("scheduled")).count();
                let summary = if sched_n > 0 {
                    format!("scheduled {sched_n} post(s)")
                } else {
                    format!("posted to {posted_n} of {} account(s)", done.len())
                };
                Ok(Outcome::with_data(summary, json!({"results": done, "file": file, "run": a.run})))
            },
        )?;

    registry
        .define::<ScheduledListArgs>("social.scheduled", "List scheduled and published posts")
        .description("Content manager feed: scheduled, posting, posted, failed and cancelled posts with their platform, account, visibility, time, post URL and error.")
        .group("social")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("List posts")),
            |ctx, a| {
                let mut posts = ctx.store.list_scheduled_posts(300)?;
                if let Some(st) = &a.status {
                    posts.retain(|r| r.get("status").and_then(Value::as_str) == Some(st.as_str()));
                }
                Ok(Outcome::with_data(format!("{} post(s)", posts.len()), json!({"posts": posts})))
            },
        )?;

    registry
        .define::<CancelArgs>("social.cancel_schedule", "Cancel a scheduled post")
        .description("Marks a scheduled (not yet posted) post cancelled so the tick will not publish it. Human-only.")
        .group("social")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .human_only()
        .handlers(
            |_, a| Ok(Plan::new(format!("Cancel scheduled post {}", a.id))),
            |ctx, a| {
                let row = ctx.store.get_scheduled_post(&a.id)?.ok_or_else(|| TroupeError::not_found(format!("no scheduled post `{}`", a.id)))?;
                if row.get("status").and_then(Value::as_str) != Some("scheduled") {
                    return Err(TroupeError::conflict(format!("post {} is {}, not scheduled", a.id, row.get("status").and_then(Value::as_str).unwrap_or("?"))));
                }
                ctx.store.set_scheduled_post_status(&a.id, "cancelled", None, None, None)?;
                Ok(Outcome::with_data(format!("post {} cancelled", a.id), json!({"id": a.id, "status": "cancelled"})))
            },
        )?;

    registry
        .define::<CancelArgs>("social.retry_post", "Retry a failed post now")
        .description("Re-runs one failed scheduled post immediately (same account, file, caption and visibility). Human-only and approval-gated; requires an idempotency key.")
        .group("social")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .human_only()
        .idempotent()
        .requires_idempotency_key()
        .handlers(
            |ctx, a| {
                let row = ctx.store.get_scheduled_post(&a.id)?.ok_or_else(|| TroupeError::not_found(format!("no scheduled post `{}`", a.id)))?;
                if row.get("status").and_then(Value::as_str) != Some("failed") {
                    return Err(TroupeError::conflict(format!("post {} is {}, not failed", a.id, row.get("status").and_then(Value::as_str).unwrap_or("?"))));
                }
                Ok(Plan::new(format!("Retry post {} to {}", a.id, row.get("platform").and_then(Value::as_str).unwrap_or("")))
                    .step("Upload the video and publish with the chosen visibility")
                    .step("Update the post record with the new outcome")
                    .requires_approval())
            },
            |ctx, a| {
                let mut row = ctx.store.get_scheduled_post(&a.id)?.ok_or_else(|| TroupeError::not_found(format!("no scheduled post `{}`", a.id)))?;
                if row.get("status").and_then(Value::as_str) != Some("failed") {
                    return Err(TroupeError::conflict(format!("post {} is {}, not failed", a.id, row.get("status").and_then(Value::as_str).unwrap_or("?"))));
                }
                row["status"] = json!("scheduled");
                row["publish_at"] = json!(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
                row["error"] = Value::Null;
                ctx.store.upsert_scheduled_post(&row)?;
                let outcome = publish_due_row(ctx, &row);
                Ok(Outcome::with_data(outcome.get("status").and_then(Value::as_str).map(|st| format!("post {} {}", a.id, st)).unwrap_or_else(|| "retried".into()), json!({"result": outcome})))
            },
        )?;

    registry
        .define::<troupe_core::capability::Empty>("social.stats", "Refresh view/like counts for posted videos")
        .description("For posted YouTube videos, fetches statistics with the connected account token and stores view/like counts on the post record. Other platforms return their stored counts (null until a source provides them). Read-only and free.")
        .group("social")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("Refresh post statistics")),
            |ctx, _| {
                let posts = ctx.store.list_scheduled_posts(300)?;
                let mut out: Vec<Value> = Vec::new();
                for row in &posts {
                    if row.get("status").and_then(Value::as_str) != Some("posted") {
                        continue;
                    }
                    let id = row.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                    let platform = row.get("platform").and_then(Value::as_str).unwrap_or("").to_string();
                    if platform == "youtube" {
                        if let (Some(pid), Ok((token, _, _))) = (row.get("post_id").and_then(Value::as_str), resolve_credential(ctx, &platform, row.get("account_id").and_then(Value::as_str))) {
                            let url = format!("https://www.googleapis.com/youtube/v3/videos?part=statistics&id={pid}");
                            if let Ok((_, resp)) = ctx.http.get(&url, Some(&token)) {
                                if let Some(stats) = resp.pointer("/items/0/statistics") {
                                    let views = stats.get("viewCount").and_then(Value::as_str).and_then(|v| v.parse::<i64>().ok());
                                    let likes = stats.get("likeCount").and_then(Value::as_str).and_then(|v| v.parse::<i64>().ok());
                                    let _ = ctx.store.set_scheduled_post_stats(&id, views, likes);
                                }
                            }
                        }
                    } else if platform == "tiktok" {
                        let vid = row.get("post_url").and_then(Value::as_str).and_then(|u| u.rsplit("/video/").next()).filter(|v| v.chars().all(|c| c.is_ascii_digit()) && !v.is_empty()).map(str::to_string);
                        if let (Some(vid), Ok((token, _, _))) = (vid, resolve_credential(ctx, &platform, row.get("account_id").and_then(Value::as_str))) {
                            if let Ok((_, resp)) = ctx.http.post_json(
                                "https://open.tiktokapis.com/v2/video/list/?fields=view_count,like_count",
                                Some(&token),
                                &json!({"filters": {"video_ids": [vid]}}),
                            ) {
                                if let Some(v0) = resp.pointer("/data/videos/0") {
                                    let views = v0.get("view_count").and_then(Value::as_i64);
                                    let likes = v0.get("like_count").and_then(Value::as_i64);
                                    let _ = ctx.store.set_scheduled_post_stats(&id, views, likes);
                                }
                            }
                        }
                    } else if platform == "instagram" || platform == "reels" {
                        if let (Some(pid), Ok((token, _, _))) = (row.get("post_id").and_then(Value::as_str), resolve_credential(ctx, &platform, row.get("account_id").and_then(Value::as_str))) {
                            let url = format!("https://graph.facebook.com/v21.0/{pid}/insights?metric=reach,likes&access_token={token}");
                            if let Ok((_, resp)) = ctx.http.get(&url, None) {
                                let metric = |name: &str| resp.get("data").and_then(Value::as_array).and_then(|a| a.iter().find(|m| m.get("name").and_then(Value::as_str) == Some(name))).and_then(|m| m.pointer("/values/0/value")).and_then(Value::as_i64);
                                let views = metric("reach");
                                let likes = metric("likes");
                                let _ = ctx.store.set_scheduled_post_stats(&id, views, likes);
                            }
                        }
                    } else if platform == "bluesky" {
                        if let Some(uri) = row.get("post_id").and_then(Value::as_str).filter(|u| u.starts_with("at://")) {
                            // getPostThread carries the exact likeCount; getLikes paginates at 50.
                            let url = format!("https://public.api.bsky.app/xrpc/app.bsky.feed.getPostThread?uri={}", url_encode(uri));
                            if let Ok((_, resp)) = ctx.http.get(&url, None) {
                                let likes = resp.pointer("/thread/post/likeCount").and_then(Value::as_i64).or_else(|| {
                                    resp.pointer("/thread/post/likeCount").and_then(Value::as_str).and_then(|v| v.parse::<i64>().ok())
                                });
                                let _ = ctx.store.set_scheduled_post_stats(&id, None, likes);
                            }
                        }
                    }
                    let fresh = ctx.store.get_scheduled_post(&id).ok().flatten().unwrap_or_else(|| row.clone());
                    out.push(json!({"id": id, "platform": platform, "post_id": fresh.get("post_id"), "view_count": fresh.get("view_count"), "like_count": fresh.get("like_count")}));
                }
                Ok(Outcome::with_data(format!("{} posted video(s) with stats", out.len()), json!({"posts": out})))
            },
        )?;

    registry
        .define::<BatchArgs>("social.schedule_batch", "Schedule many posts at once")
        .description("Queues many posts (bulk video scheduling): each item posts to the batch accounts (or its own) at schedule_at, spaced by interval_seconds. One approval covers the whole batch; the tick publishes each when due. Human-only; requires an idempotency key.")
        .group("social")
        .tier(Tier::Remote)
        .effect(Effect::Remote)
        .human_only()
        .idempotent()
        .requires_idempotency_key()
        .handlers(
            |_, a| {
                if a.items.is_empty() || a.items.len() > 50 {
                    return Err(TroupeError::invalid("schedule_batch needs 1..=50 items"));
                }
                let at = parse_schedule(&a.schedule_at)?;
                Ok(Plan::new(format!("Schedule {} post(s) from {}", a.items.len(), at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)))
                    .step("Queue every item against its accounts")
                    .step(if a.interval_seconds.unwrap_or(0) > 0 { format!("Space items by {}s", a.interval_seconds.unwrap()) } else { "All items at the same time".into() })
                    .requires_approval())
            },
            |ctx, a| {
                if a.items.is_empty() || a.items.len() > 50 {
                    return Err(TroupeError::invalid("schedule_batch needs 1..=50 items"));
                }
                let start = parse_schedule(&a.schedule_at)?;
                let step = chrono::Duration::seconds(a.interval_seconds.unwrap_or(0).max(0));
                let accounts = read_accounts(ctx);
                let mut queued: Vec<Value> = Vec::new();
                for (i, item) in a.items.iter().enumerate() {
                    let (file, caption) = resolve_item(ctx, &item.file, &item.run, &item.caption)?;
                    let targets: Vec<(String, Option<String>, String)> = {
                        let list = item.accounts.as_ref().filter(|l| !l.is_empty()).unwrap_or(&a.accounts);
                        let mut v = Vec::new();
                        for t in list {
                            let vis = normalize_visibility(&t.platform.to_lowercase(), t.visibility.as_deref().unwrap_or("public")).unwrap_or_else(|_| "public".to_string());
                            v.push((t.platform.to_lowercase(), t.account_id.clone(), vis));
                        }
                        v
                    };
                    if targets.is_empty() {
                        return Err(TroupeError::invalid("schedule_batch needs at least one target account"));
                    }
                    let at = start + step * i as i32;
                    for (platform, account_id, visibility) in &targets {
                        let label = account_id.as_ref().and_then(|id| accounts.iter().find(|x| &x.id == id)).map(|x| x.label.clone()).unwrap_or_else(|| platform.clone());
                        let id = format!("post_{}", uuid::Uuid::new_v4().simple());
                        ctx.store.upsert_scheduled_post(&json!({
                            "id": id, "platform": platform, "account_id": account_id, "account_label": label,
                            "file": file, "caption": caption, "visibility": visibility,
                            "publish_at": at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
                            "status": "scheduled", "run_id": item.run,
                        }))?;
                        queued.push(json!({"id": id, "platform": platform, "account": label, "publish_at": at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)}));
                    }
                }
                let n = queued.len();
                Ok(Outcome::with_data(format!("scheduled {n} post(s)"), json!({"scheduled": queued})))
            },
        )?;

    registry
        .define::<troupe_core::capability::Empty>("social.tick", "Publish every scheduled post that is due")
        .description("Posts every scheduled post whose time has come, using the account token stored at schedule time. Idempotent and safe to call on a timer (the server does). Returns what ran.")
        .group("social")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("Publish due scheduled posts")),
            |ctx, _| {
                let now = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
                let due = ctx.store.due_scheduled_posts(&now)?;
                let mut ran: Vec<Value> = Vec::new();
                for row in &due {
                    ran.push(publish_due_row(ctx, row));
                }
                let n = ran.len();
                Ok(Outcome::with_data(format!("{n} scheduled post(s) ran"), json!({"ran": ran})))
            },
        )?;

    Ok(())
}
