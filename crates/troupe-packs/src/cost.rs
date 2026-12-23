//! Per-clip cost ledger: `data/cost_log.csv` under the troupe home.
//!
//! Columns: clip_id, character_id, stage, provider, model, units, usd, retries, timestamp.
//! `units` is seconds for video/TTS and images (or 1) for stills; local stages
//! are still logged with usd 0 so the ledger shows the whole picture.

use std::io::Write;
use std::path::PathBuf;

use serde_json::Value;

use troupe_core::{Ctx, Result, TroupeError};

pub const COLUMNS: &str = "clip_id,character_id,stage,provider,model,units,usd,retries,timestamp";

/// One row of the per-clip ledger.
#[derive(Debug, Clone)]
pub struct CostRow {
    pub clip_id: String,
    pub character_id: String,
    pub stage: String,
    pub provider: String,
    pub model: String,
    pub units: f64,
    pub usd: f64,
    pub retries: u32,
    pub timestamp: String,
}

impl CostRow {
    pub fn to_csv_line(&self) -> String {
        let esc = |s: &str| {
            if s.contains(',') || s.contains('"') || s.contains('\n') {
                format!("\"{}\"", s.replace('"', "\"\""))
            } else {
                s.to_string()
            }
        };
        format!(
            "{},{},{},{},{},{:.3},{:.6},{},{}",
            esc(&self.clip_id),
            esc(&self.character_id),
            esc(&self.stage),
            esc(&self.provider),
            esc(&self.model),
            self.units,
            self.usd,
            self.retries,
            esc(&self.timestamp)
        )
    }
}

/// Parse one CSV line back into a `CostRow` (the inverse of `to_csv_line`).
/// Returns None when the line is not a ledger row (header, blank, wrong shape).
pub fn parse_csv_line(line: &str) -> Option<CostRow> {
    // A quoted field may contain commas; split on commas outside quotes.
    let mut fields: Vec<String> = Vec::with_capacity(9);
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes && chars.peek() == Some(&'"') => { cur.push('"'); chars.next(); }
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => { fields.push(std::mem::take(&mut cur)); }
            _ => cur.push(c),
        }
    }
    fields.push(cur);
    if fields.len() != 9 {
        return None;
    }
    let units: f64 = fields[5].parse().ok()?;
    let usd: f64 = fields[6].parse().ok()?;
    let retries: u32 = fields[7].parse().ok()?;
    Some(CostRow {
        clip_id: fields[0].clone(),
        character_id: fields[1].clone(),
        stage: fields[2].clone(),
        provider: fields[3].clone(),
        model: fields[4].clone(),
        units,
        usd,
        retries,
        timestamp: fields[8].clone(),
    })
}

/// Every ledger row for one clip id, oldest first (for re-render without
/// re-spending: a previous run of the same script already paid for these).
pub fn rows_for_clip(ctx: &Ctx, clip_id: &str) -> Vec<CostRow> {
    let Ok(text) = std::fs::read_to_string(cost_log_path(ctx)) else { return Vec::new() };
    text.lines().filter_map(parse_csv_line).filter(|r| r.clip_id == clip_id).collect()
}

/// The csv path: `data/cost_log.csv` under the troupe home.
pub fn cost_log_path(ctx: &Ctx) -> PathBuf {
    ctx.paths.root.join("data").join("cost_log.csv")
}

/// Append rows, creating the file and its header when needed. The header line
/// beginning `# ` is documentation and ignored by parsers that skip comments.
pub fn append_rows(ctx: &Ctx, rows: &[CostRow]) -> Result<()> {
    let path = cost_log_path(ctx);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| TroupeError::internal(format!("cannot create {}: {e}", parent.display())))?;
    }
    let needs_header = !path.exists() || std::fs::metadata(&path).map(|m| m.len() == 0).unwrap_or(true);
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| TroupeError::internal(format!("cannot open {}: {e}", path.display())))?;
    if needs_header {
        writeln!(f, "{COLUMNS}").map_err(|e| TroupeError::internal(e.to_string()))?;
    }
    for r in rows {
        writeln!(f, "{}", r.to_csv_line()).map_err(|e| TroupeError::internal(e.to_string()))?;
    }
    Ok(())
}

/// Write one clip's own cost ledger as CSV/JSON under its output dir.
pub fn write_clip_cost(clip_dir: &std::path::Path, rows: &[CostRow]) -> Result<()> {
    let mut out = format!("{COLUMNS}\n");
    for r in rows {
        out.push_str(&r.to_csv_line());
        out.push('\n');
    }
    std::fs::write(clip_dir.join("cost.csv"), out).map_err(|e| TroupeError::internal(e.to_string()))?;
    let total: f64 = rows.iter().map(|r| r.usd).sum();
    let by_stage: serde_json::Map<String, Value> = {
        let mut m = serde_json::Map::new();
        for r in rows {
            let e = m.entry(r.stage.clone()).or_insert_with(|| Value::from(0.0));
            let prev = e.as_f64().unwrap_or(0.0);
            *e = Value::from(((prev + r.usd) * 1e6).round() / 1e6);
        }
        m
    };
    let doc = serde_json::json!({"total_usd": (total * 1e6).round() / 1e6, "by_stage": by_stage, "rows": rows.len()});
    std::fs::write(clip_dir.join("cost.json"), serde_json::to_string_pretty(&doc).unwrap()).map_err(|e| TroupeError::internal(e.to_string()))?;
    Ok(())
}

/// Parse the cost log back (for `beat.cost`). Returns every row whose clip id
/// matches when given.
pub fn read_rows(ctx: &Ctx, clip_id: Option<&str>) -> Result<Vec<Value>> {
    let path = cost_log_path(ctx);
    let Ok(text) = std::fs::read_to_string(&path) else { return Ok(Vec::new()) };
    let mut out = Vec::new();
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");
    let has_header = first.starts_with("clip_id,");
    let mut header: Vec<&str> = if has_header { first.split(',').collect() } else { COLUMNS.split(',').collect() };
    let mut all: Vec<&str> = Vec::new();
    if !has_header {
        all.push(first);
    }
    all.extend(lines);
    if !has_header {
        // No header line: fixed column order.
        header = COLUMNS.split(',').collect();
    }
    for line in all {
        if line.trim().is_empty() {
            continue;
        }
        let cols = split_csv(line);
        let mut obj = serde_json::Map::new();
        for (i, h) in header.iter().enumerate() {
            let v = cols.get(i).cloned().unwrap_or_default();
            let field = match *h {
                "units" | "usd" => serde_json::from_str::<f64>(&v).map(Value::from).unwrap_or(Value::from(0.0)),
                "retries" => serde_json::from_str::<u64>(&v).map(Value::from).unwrap_or(Value::from(0)),
                _ => Value::from(v),
            };
            obj.insert(h.to_string(), field);
        }
        let v = Value::Object(obj);
        if clip_id.map(|c| v.get("clip_id").and_then(Value::as_str) == Some(c)).unwrap_or(true) {
            out.push(v);
        }
    }
    Ok(out)
}

fn split_csv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_q && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => in_q = !in_q,
            ',' if !in_q => {
                out.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cost_row_escapes_commas() {
        let r = CostRow { clip_id: "a,b".into(), character_id: "margo".into(), stage: "tts".into(), provider: "openrouter_tts".into(), model: "m".into(), units: 12.0, usd: 0.00018, retries: 0, timestamp: "2026-01-01T00:00:00Z".into() };
        assert_eq!(r.to_csv_line(), "\"a,b\",margo,tts,openrouter_tts,m,12.000,0.000180,0,2026-01-01T00:00:00Z");
    }

    #[test]
    fn rows_are_appended_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let store = std::sync::Arc::new(troupe_core::Store::open_in_memory().unwrap());
        let paths = std::sync::Arc::new(troupe_core::Paths::rooted(dir.path()));
        let settings = std::sync::Arc::new(troupe_core::Settings::default());
        let ctx = Ctx::new(store, paths, settings, troupe_core::Actor::human(troupe_core::Surface::Cli), troupe_core::Surface::Cli);
        append_rows(&ctx, &[CostRow { clip_id: "c1".into(), character_id: "margo".into(), stage: "still".into(), provider: "openrouter".into(), model: "m".into(), units: 1.0, usd: 0.03, retries: 0, timestamp: "t1".into() }]).unwrap();
        append_rows(&ctx, &[CostRow { clip_id: "c2".into(), character_id: "dev".into(), stage: "tts".into(), provider: "openrouter_tts".into(), model: "v".into(), units: 20.0, usd: 0.0002, retries: 1, timestamp: "t2".into() }]).unwrap();
        let rows = read_rows(&ctx, Some("c1")).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["stage"], "still");
        assert!((rows[0]["usd"].as_f64().unwrap() - 0.03).abs() < 1e-9);
        assert_eq!(read_rows(&ctx, None).unwrap().len(), 2);
    }

    #[test]
    fn a_ledger_line_round_trips() {
        let row = CostRow { clip_id: "c1".into(), character_id: "margo".into(), stage: "video, anchor".into(), provider: "beatapi".into(), model: "muse".into(), units: 5.0, usd: 0.25, retries: 0, timestamp: "2026-01-01T00:00:00Z".into() };
        let line = row.to_csv_line();
        let back = parse_csv_line(&line).unwrap();
        assert_eq!(back.clip_id, "c1");
        assert_eq!(back.stage, "video, anchor", "a quoted comma survives");
        assert!((back.usd - 0.25).abs() < 1e-9);
        assert!(parse_csv_line(COLUMNS).is_none(), "the header is not a row");
        assert!(parse_csv_line("").is_none());
    }
}
