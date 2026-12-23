//! The OpenRouter client: text, image, asynchronous video and speech.
//!
//! The endpoints are documented at `openrouter.ai/docs`. Video is submit,
//! poll, download; the polling URL and download URLs returned by OpenRouter are
//! used as returned and are checked against the configured origin before a
//! bearer token is attached.

use serde_json::{json, Value};

use troupe_core::{Ctx, Result, TroupeError};

/// A submitted asynchronous job.
#[derive(Debug, Clone)]
pub struct Submitted {
    pub id: String,
    pub polling_url: String,
    pub status: String,
}

/// A polled job.
#[derive(Debug, Clone)]
pub struct JobStatus {
    pub id: String,
    pub status: String,
    pub unsigned_urls: Vec<String>,
    pub signed_urls: Vec<String>,
    pub cost: Option<f64>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct Client<'a> {
    ctx: &'a Ctx,
}

impl<'a> Client<'a> {
    pub fn new(ctx: &'a Ctx) -> Self {
        Self { ctx }
    }

    fn origin(&self) -> &str {
        self.ctx.settings.openrouter_origin.trim_end_matches('/')
    }

    fn token(&self) -> Result<&str> {
        self.ctx
            .settings
            .api_key()
            .filter(|k| !k.is_empty())
            .ok_or_else(|| TroupeError::invalid("OPENROUTER_API_KEY is not set"))
    }

    /// Reject any URL that is not on the configured origin before a token is
    /// attached to a request.
    fn same_origin(&self, url: &str) -> bool {
        url.starts_with(&format!("{}/api/v1/", self.origin()))
    }

    // ---- text -----------------------------------------------------------

    /// Chat completion. Returns the assistant's text.
    pub fn chat(&self, model: &str, system: Option<&str>, user: &str, max_tokens: Option<u32>) -> Result<String> {
        let mut messages = Vec::new();
        if let Some(s) = system {
            messages.push(json!({"role": "system", "content": s}));
        }
        messages.push(json!({"role": "user", "content": user}));
        let mut body = json!({ "model": model, "messages": messages });
        if let Some(m) = max_tokens {
            body["max_tokens"] = json!(m);
        }
        let url = format!("{}/api/v1/chat/completions", self.origin());
        let (_, v) = self
            .ctx
            .http
            .post_json(&url, Some(self.token()?), &body)
            .map_err(TroupeError::provider)?;
        let text = v
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .ok_or_else(|| TroupeError::provider(format!("no text in chat response: {v}")))?;
        Ok(text.to_string())
    }

    // ---- images ---------------------------------------------------------

    /// Generate an image and return `(urls, cost_usd, generation_id)`.
    pub fn generate_image(
        &self,
        model: &str,
        prompt: &str,
        aspect_ratio: Option<&str>,
        resolution: Option<&str>,
        n: u32,
        reference_urls: &[String],
    ) -> Result<(Vec<String>, Option<f64>, Option<String>)> {
        let mut body = json!({
            "model": model,
            "prompt": prompt,
            "response_format": "url",
            "n": n.max(1),
        });
        if let Some(ar) = aspect_ratio {
            body["aspect_ratio"] = json!(ar);
        }
        if let Some(res) = resolution {
            body["resolution"] = json!(res);
        }
        if !reference_urls.is_empty() {
            body["input_references"] = reference_urls
                .iter()
                .map(|u| json!({"type": "image_url", "image_url": {"url": u}}))
                .collect();
        }
        let url = format!("{}/api/v1/images", self.origin());
        let (_, v) = self
            .ctx
            .http
            .post_json(&url, Some(self.token()?), &body)
            .map_err(TroupeError::provider)?;
        let mut urls = Vec::new();
        for item in v.get("data").and_then(Value::as_array).into_iter().flatten() {
            if let Some(u) = item.get("url").and_then(Value::as_str) {
                urls.push(u.to_string());
            } else if let Some(b64) = item.get("b64_json").and_then(Value::as_str) {
                urls.push(format!("data:image/png;base64,{b64}"));
            }
        }
        if urls.is_empty() {
            return Err(TroupeError::provider(format!(
                "OpenRouter returned no image data for this generation: {}",
                v.to_string().chars().take(300).collect::<String>()
            )));
        }
        let cost = v.pointer("/usage/cost").and_then(Value::as_f64);
        let gen_id = v.get("id").and_then(Value::as_str).map(str::to_string);
        Ok((urls, cost, gen_id))
    }

    // ---- video ----------------------------------------------------------

    /// Submit a video job.
    pub fn submit_video(&self, body: &Value) -> Result<Submitted> {
        let url = format!("{}/api/v1/videos", self.origin());
        let (_, v) = self
            .ctx
            .http
            .post_json(&url, Some(self.token()?), body)
            .map_err(TroupeError::provider)?;
        let id = v.get("id").and_then(Value::as_str).ok_or_else(|| TroupeError::provider(format!("no job id: {v}")))?.to_string();
        let polling_url = v
            .get("polling_url")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("{}/api/v1/videos/{id}", self.origin()));
        if !self.same_origin(&polling_url) {
            return Err(TroupeError::provider("OpenRouter returned a polling URL outside its origin"));
        }
        let status = v.get("status").and_then(Value::as_str).unwrap_or("pending").to_string();
        Ok(Submitted { id, polling_url, status })
    }

    /// Poll a video job once.
    pub fn poll_video(&self, polling_url: &str) -> Result<JobStatus> {
        if !self.same_origin(polling_url) {
            return Err(TroupeError::provider("refusing to poll a job URL outside the configured origin"));
        }
        let (_, v) = self
            .ctx
            .http
            .get(polling_url, Some(self.token()?))
            .map_err(TroupeError::provider)?;
        Ok(parse_job(&v))
    }

    /// Download a completed video's bytes. Same-origin (unsigned) URLs use
    /// the API token; provider-signed URLs on other https hosts are fetched
    /// without a token (the signature is the credential, and sending our
    /// bearer token to a third-party host would leak it).
    pub fn download_video(&self, url: &str) -> Result<Vec<u8>> {
        if self.same_origin(url) {
            return self.ctx.http.download(url, Some(self.token()?)).map_err(TroupeError::provider);
        }
        if url.starts_with("https://") {
            return self.ctx.http.download(url, None).map_err(TroupeError::provider);
        }
        Err(TroupeError::provider("refusing to download a video from a non-https URL outside the configured origin"))
    }

    /// List video models (public, no key).
    pub fn video_models(&self) -> Result<Vec<Value>> {
        let url = format!("{}/api/v1/videos/models", self.origin());
        let (_, v) = self.ctx.http.get(&url, None).map_err(TroupeError::provider)?;
        Ok(v.get("data").and_then(Value::as_array).cloned().unwrap_or_default())
    }

    /// List image models (public, no key).
    pub fn image_models(&self) -> Result<Vec<Value>> {
        let url = format!("{}/api/v1/images/models", self.origin());
        let (_, v) = self.ctx.http.get(&url, None).map_err(TroupeError::provider)?;
        Ok(v.get("data").and_then(Value::as_array).cloned().unwrap_or_default())
    }

    /// List text/chat models (public, no key): the id, name and context length.
    pub fn text_models(&self) -> Result<Vec<Value>> {
        let url = format!("{}/api/v1/models", self.origin());
        let (_, v) = self.ctx.http.get(&url, None).map_err(TroupeError::provider)?;
        let list = v.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(list
            .into_iter()
            .filter_map(|m| {
                let id = m.get("id").and_then(Value::as_str)?;
                // Chat/completion models only: the catalogue mixes modalities.
                let arch = m.pointer("/architecture/modality").and_then(Value::as_str).unwrap_or("text->text");
                if !arch.starts_with("text->") || (!arch.contains("text") && arch != "text->text") {
                    return None;
                }
                Some(json!({"id": id, "name": m.get("name").and_then(Value::as_str).unwrap_or(id), "context": m.get("context_length").and_then(Value::as_i64)}))
            })
            .collect())
    }

    /// List speech models (public, no key).
    pub fn speech_models(&self) -> Result<Vec<Value>> {
        let url = format!("{}/api/v1/audio/speech/models", self.origin());
        let (_, v) = self.ctx.http.get(&url, None).map_err(TroupeError::provider)?;
        Ok(v.get("data").and_then(Value::as_array).cloned().unwrap_or_default())
    }

    // ---- speech ---------------------------------------------------------

    /// Generate speech, returning audio bytes and the media type.
    pub fn speak(
        &self,
        model: &str,
        input: &str,
        voice: Option<&str>,
        instructions: Option<&str>,
        format: &str,
    ) -> Result<(Vec<u8>, String)> {
        let mut body = json!({
            "model": model,
            "input": input,
            "response_format": format,
        });
        if let Some(v) = voice {
            body["voice"] = json!(v);
        }
        if let Some(i) = instructions {
            body["instructions"] = json!(i);
        }
        let url = format!("{}/api/v1/audio/speech", self.origin());
        let (bytes, ct) = self
            .ctx
            .http
            .post_bytes(&url, Some(self.token()?), &body)
            .map_err(TroupeError::provider)?;
        Ok((bytes, ct))
    }
}

fn parse_job(v: &Value) -> JobStatus {
    let strings = |key: &str| -> Vec<String> {
        v.get(key)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
            .unwrap_or_default()
    };
    JobStatus {
        id: v.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
        status: v.get("status").and_then(Value::as_str).unwrap_or("unknown").to_string(),
        unsigned_urls: strings("unsigned_urls"),
        signed_urls: strings("urls"),
        cost: v.pointer("/usage/cost").and_then(Value::as_f64),
        error: v.get("error").and_then(Value::as_str).map(str::to_string),
    }
}
