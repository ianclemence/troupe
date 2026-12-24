//! The shared context a handler receives, and the typed-argument helper.

use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde_json::Value;
use schemars::JsonSchema;

use crate::capability::{Actor, Surface};
use crate::config::Settings;
use crate::error::Result;
use crate::paths::Paths;
use crate::store::Store;

/// Everything a capability handler may need. Cheap to clone; the store and
/// paths are behind `Arc`.
#[derive(Clone)]
pub struct Ctx {
    pub store: Arc<Store>,
    pub paths: Arc<Paths>,
    pub settings: Arc<Settings>,
    pub actor: Actor,
    pub surface: Surface,
    pub run_id: Option<String>,
    pub dry_run: bool,
    /// True only when the dispatcher is executing this call with a human's
    /// granted approval (Approval::Granted). Handlers that need to know a
    /// human approved *this* invocation (e.g. MCP trust `ask`) read this;
    /// it is never settable by a caller-supplied argument or actor claim.
    pub approval_granted: bool,
    /// The HTTP client, created once and shared.
    pub http: Arc<Http>,
}

impl Ctx {
    pub fn new(
        store: Arc<Store>,
        paths: Arc<Paths>,
        settings: Arc<Settings>,
        actor: Actor,
        surface: Surface,
    ) -> Self {
        Self { store, paths, settings, actor, surface, run_id: None, dry_run: false, approval_granted: false, http: Arc::new(Http::default()) }
    }

    pub fn with_run(mut self, run_id: Option<String>) -> Self {
        self.run_id = run_id;
        self
    }

    pub fn with_dry_run(mut self, dry: bool) -> Self {
        self.dry_run = dry;
        self
    }

    /// Deserialize typed arguments, turning a shape error into `Invalid`.
    pub fn parse<A: DeserializeOwned>(&self, args: &Value) -> Result<A> {
        let args = if args.is_null() { &Value::Object(Default::default()) } else { args };
        serde_json::from_value(args.clone()).map_err(|e| crate::error::TroupeError::invalid(e.to_string()))
    }

    pub fn is_agent(&self) -> bool {
        self.actor.is_agent()
    }
}

/// The shared HTTP transport. `ureq`'s agent is cheap and reuses connections.
pub struct Http {
    agent: ureq::Agent,
}

impl Default for Http {
    fn default() -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(20))
            .build();
        Self { agent }
    }
}

impl Http {
    pub fn get(&self, url: &str, token: Option<&str>) -> std::result::Result<(u16, Value), String> {
        let mut req = self.agent.get(url);
        if let Some(t) = token {
            req = req.set("Authorization", &format!("Bearer {t}"));
        }
        match req.call() {
            Ok(resp) => {
                let status = resp.status();
                let body = resp.into_string().map_err(|e| e.to_string())?;
                Ok((status, serde_json::from_str(&body).unwrap_or(Value::String(body))))
            }
            Err(ureq::Error::Status(code, resp)) => {
                let body = resp.into_string().unwrap_or_default();
                Err(format!("HTTP {code}: {body}"))
            }
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn post_json(
        &self,
        url: &str,
        token: Option<&str>,
        body: &Value,
    ) -> std::result::Result<(u16, Value), String> {
        let mut req = self.agent.post(url).set("Content-Type", "application/json");
        if let Some(t) = token {
            req = req.set("Authorization", &format!("Bearer {t}"));
        }
        match req.send_json(body) {
            Ok(resp) => {
                let status = resp.status();
                let text = resp.into_string().map_err(|e| e.to_string())?;
                Ok((status, serde_json::from_str(&text).unwrap_or(Value::String(text))))
            }
            Err(ureq::Error::Status(code, resp)) => {
                let body = resp.into_string().unwrap_or_default();
                Err(format!("HTTP {code}: {body}"))
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// POST JSON with extra headers, returning JSON.
    pub fn post_json_with_headers(
        &self,
        url: &str,
        token: Option<&str>,
        headers: &[(String, String)],
        body: &Value,
    ) -> std::result::Result<(u16, Value), String> {
        let mut req = self.agent.post(url).set("Content-Type", "application/json");
        if let Some(t) = token {
            req = req.set("Authorization", &format!("Bearer {t}"));
        }
        for (k, v) in headers {
            req = req.set(k, v);
        }
        match req.send_json(body) {
            Ok(resp) => {
                let status = resp.status();
                let text = resp.into_string().map_err(|e| e.to_string())?;
                Ok((status, serde_json::from_str(&text).unwrap_or(Value::String(text))))
            }
            Err(ureq::Error::Status(code, resp)) => {
                let body = resp.into_string().unwrap_or_default();
                Err(format!("HTTP {code}: {body}"))
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// POST that expects JSON and returns a typed value.
    pub fn post_json_typed<T: DeserializeOwned>(
        &self,
        url: &str,
        token: Option<&str>,
        body: &Value,
    ) -> std::result::Result<T, String> {
        let (_, v) = self.post_json(url, token, body)?;
        serde_json::from_value(v).map_err(|e| format!("response did not match: {e}"))
    }

    /// POST JSON and receive raw bytes (audio) plus content type.
    pub fn post_bytes(
        &self,
        url: &str,
        token: Option<&str>,
        body: &Value,
    ) -> std::result::Result<(Vec<u8>, String), String> {
        let mut req = self.agent.post(url).set("Content-Type", "application/json");
        if let Some(t) = token {
            req = req.set("Authorization", &format!("Bearer {t}"));
        }
        match req.send_json(body) {
            Ok(resp) => {
                let ct = resp.header("content-type").unwrap_or("").to_string();
                let mut buf = Vec::new();
                use std::io::Read;
                resp.into_reader().read_to_end(&mut buf).map_err(|e| e.to_string())?;
                Ok((buf, ct))
            }
            Err(ureq::Error::Status(code, resp)) => {
                let body = resp.into_string().unwrap_or_default();
                Err(format!("HTTP {code}: {body}"))
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// POST raw bytes with an explicit content type (e.g. AT Protocol blob uploads).
    pub fn post_raw(
        &self,
        url: &str,
        token: Option<&str>,
        body: &[u8],
        content_type: &str,
    ) -> std::result::Result<(u16, Value), String> {
        let mut req = self.agent.post(url).set("Content-Type", content_type);
        if let Some(t) = token {
            req = req.set("Authorization", &format!("Bearer {t}"));
        }
        match req.send_bytes(body) {
            Ok(resp) => {
                let status = resp.status();
                let text = resp.into_string().map_err(|e| e.to_string())?;
                Ok((status, serde_json::from_str(&text).unwrap_or(Value::String(text))))
            }
            Err(ureq::Error::Status(code, resp)) => {
                let body = resp.into_string().unwrap_or_default();
                Err(format!("HTTP {code}: {body}"))
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// PUT raw bytes to a URL (resumable upload steps).
    pub fn put_bytes(
        &self,
        url: &str,
        bytes: &[u8],
        headers: &[(&str, &str)],
        extra: &[(&str, &str)],
    ) -> std::result::Result<u16, String> {
        let mut req = self.agent.put(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        for (k, v) in extra {
            req = req.set(k, v);
        }
        match req.send_bytes(bytes) {
            Ok(resp) => Ok(resp.status()),
            Err(ureq::Error::Status(code, resp)) => {
                let body = resp.into_string().unwrap_or_default();
                Err(format!("HTTP {code}: {body}"))
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// PUT raw bytes (a resumable upload's media step) and return the JSON
    /// response body, so callers can read the created resource's id.
    pub fn put_bytes_json(
        &self,
        url: &str,
        token: Option<&str>,
        bytes: &[u8],
        content_type: &str,
    ) -> std::result::Result<(u16, Value), String> {
        let mut req = self.agent.put(url).set("Content-Type", content_type);
        if let Some(t) = token {
            req = req.set("Authorization", &format!("Bearer {t}"));
        }
        match req.send_bytes(bytes) {
            Ok(resp) => {
                let status = resp.status();
                let text = resp.into_string().map_err(|e| e.to_string())?;
                Ok((status, serde_json::from_str(&text).unwrap_or(Value::String(text))))
            }
            Err(ureq::Error::Status(code, resp)) => {
                let body = resp.into_string().unwrap_or_default();
                Err(format!("HTTP {code}: {body}"))
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// PUT a JSON body and return JSON.
    pub fn put_json(
        &self,
        url: &str,
        token: &str,
        body: &Value,
    ) -> std::result::Result<(u16, Value), String> {
        let mut req = self.agent.put(url).set("Content-Type", "application/json").set("Authorization", &format!("Bearer {token}"));
        let res = if body.is_null() { req.send_string("") } else { req.send_json(body) };
        match res {
            Ok(resp) => {
                let status = resp.status();
                let text = resp.into_string().map_err(|e| e.to_string())?;
                Ok((status, serde_json::from_str(&text).unwrap_or(Value::String(text))))
            }
            Err(ureq::Error::Status(code, resp)) => {
                let b = resp.into_string().unwrap_or_default();
                Err(format!("HTTP {code}: {b}"))
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// POST JSON with headers and capture the response's `Location` (for a
    /// resumable upload's start request) alongside the JSON body.
    pub fn post_json_headers_capture(
        &self,
        url: &str,
        token: &str,
        headers: &[(&str, &str)],
        body: &Value,
    ) -> std::result::Result<(u16, Value), String> {
        let mut req = self
            .agent
            .post(url)
            .set("Content-Type", "application/json")
            .set("Authorization", &format!("Bearer {token}"));
        for (k, v) in headers {
            req = req.set(k, v);
        }
        match req.send_json(body) {
            Ok(resp) => {
                let status = resp.status();
                let location = resp.header("location").map(str::to_string);
                let text = resp.into_string().unwrap_or_default();
                let mut v = serde_json::from_str(&text).unwrap_or_else(|_| Value::Null);
                if let Some(loc) = location {
                    if v.is_null() {
                        v = serde_json::json!({});
                    }
                    if let Some(obj) = v.as_object_mut() {
                        obj.insert("location".into(), serde_json::json!(loc));
                    }
                }
                Ok((status, v))
            }
            Err(ureq::Error::Status(code, resp)) => {
                let b = resp.into_string().unwrap_or_default();
                Err(format!("HTTP {code}: {b}"))
            }
            Err(e) => Err(e.to_string()),
        }
    }

    /// Download a URL (with an optional bearer token) to bytes.
    pub fn download(&self, url: &str, token: Option<&str>) -> std::result::Result<Vec<u8>, String> {
        let mut req = self.agent.get(url);
        if let Some(t) = token {
            req = req.set("Authorization", &format!("Bearer {t}"));
        }
        match req.call() {
            Ok(resp) => {
                let mut buf = Vec::new();
                use std::io::Read;
                resp.into_reader().read_to_end(&mut buf).map_err(|e| e.to_string())?;
                Ok(buf)
            }
            Err(ureq::Error::Status(code, _)) => Err(format!("HTTP {code} while downloading")),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Derive a JSON Schema for an argument struct.
pub fn schema_of<A: JsonSchema>() -> Value {
    crate::capability::normalize_schema(serde_json::to_value(schemars::schema_for!(A)).unwrap_or(Value::Null))
}
