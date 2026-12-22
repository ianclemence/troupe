//! Timed captions: SubRip (.srt) and WebVTT (.vtt) parse and write, in pure Rust.
//!
//! Modelled on FilmCraft's caption model: a caption is a cue with an in/out
//! time and text (a WebVTT cue id and the cue settings are kept for round
//! trips). The reader is forgiving — BOM, CRLF, `.` or `,` milliseconds, a
//! missing index and a missing hours field are all accepted — because caption
//! files in the wild are written by many tools.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One caption cue.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct Cue {
    /// Start time in seconds.
    pub start: f64,
    /// End time in seconds.
    pub end: f64,
    /// The spoken text (may contain newlines).
    pub text: String,
    /// Optional WebVTT cue id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Optional WebVTT cue settings kept verbatim (e.g. `align:start position:10%`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<String>,
}

/// A parsed caption document.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Captions {
    pub cues: Vec<Cue>,
}

impl Captions {
    pub fn len(&self) -> usize {
        self.cues.len()
    }
    pub fn is_empty(&self) -> bool {
        self.cues.is_empty()
    }
    /// Cues that end after they start, sorted by start time.
    pub fn normalized(&self) -> Captions {
        let mut cues: Vec<Cue> = self.cues.iter().filter(|c| c.end > c.start).cloned().collect();
        cues.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
        Captions { cues }
    }
}

/// Parse a timestamp `HH:MM:SS.mmm` or `MM:SS.mmm` (or `,` for decimals) to seconds.
pub fn parse_timestamp(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    let (h, m, sec): (f64, f64, f64) = match parts.as_slice() {
        [hh, mm, ss] => (hh.parse().ok()?, mm.parse().ok()?, ss.parse().ok()?),
        [mm, ss] => (0.0, mm.parse().ok()?, ss.parse().ok()?),
        _ => return None,
    };
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// Format seconds as `HH:MM:SS.mmm`.
pub fn format_timestamp(seconds: f64) -> String {
    let total_ms = (seconds.max(0.0) * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_s = total_ms / 1000;
    let s = total_s % 60;
    let m = (total_s / 60) % 60;
    let h = total_s / 3600;
    format!("{h:02}:{m:02}:{s:02}.{ms:03}")
}

/// SubRip wants a comma before the milliseconds (`HH:MM:SS,mmm`).
pub fn format_timestamp_srt(seconds: f64) -> String {
    format_timestamp(seconds).replace('.', ",")
}

fn parse_cues(text: &str, vtt: bool) -> Captions {
    let text = text.trim_start_matches('\u{feff}');
    let mut cues = Vec::new();
    // Split into blocks by blank lines (handles CRLF).
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block.lines().collect();
        if lines.is_empty() {
            continue;
        }
        // Skip NOTE blocks (WebVTT comments) and STYLE/REGION headers.
        let first = lines[0].trim();
        if vtt && (first.starts_with("NOTE") || first.starts_with("STYLE") || first.starts_with("REGION") || first.trim().is_empty()) {
            continue;
        }
        // Find the timeline line: the first line containing "-->".
        let Some(tl_idx) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let id = if tl_idx > 0 {
            let candidate = lines[tl_idx - 1].trim().to_string();
            if candidate.is_empty() || candidate.chars().all(|c| c.is_ascii_digit()) && !vtt {
                None
            } else {
                Some(candidate)
            }
        } else {
            None
        };
        let tl = lines[tl_idx];
        let (left, right) = tl.split_once("-->").unwrap();
        let Some(start) = parse_timestamp(left.trim()) else { continue };
        // The right side may carry WebVTT cue settings after the timestamp.
        let right = right.trim();
        let (end_str, settings) = if vtt {
            match right.split_once(char::is_whitespace) {
                Some((e, rest)) => (e.trim(), Some(rest.trim().to_string())),
                None => (right, None),
            }
        } else {
            (right.split_whitespace().next().unwrap_or(""), None)
        };
        let Some(end) = parse_timestamp(end_str) else { continue };
        let text_lines = &lines[tl_idx + 1..];
        let cue_text = text_lines.join("\n").trim().to_string();
        if cue_text.is_empty() {
            continue;
        }
        cues.push(Cue {
            start,
            end,
            text: cue_text,
            id,
            settings: settings.filter(|s| !s.is_empty()),
        });
    }
    Captions { cues }
}

/// Parse SubRip (.srt) or WebVTT (.vtt) text. The format is detected from the
/// `WEBVTT` header or by the content, not the file name.
pub fn parse(text: &str) -> Captions {
    let vtt = text.trim_start_matches('\u{feff}').trim_start().starts_with("WEBVTT") || text.contains("-->") && text.contains('.') && !text.contains(',');
    // Timestamps with a comma are SubRip; a WEBVTT header is WebVTT.
    let is_vtt = text.trim_start_matches('\u{feff}').trim_start().starts_with("WEBVTT");
    parse_cues(text, is_vtt || vtt && is_vtt)
}

/// Write cues as SubRip (.srt) text.
pub fn to_srt(cues: &[Cue]) -> String {
    let mut out = String::new();
    for (i, c) in cues.iter().enumerate() {
        out.push_str(&format!("{}\n{} --> {}\n{}\n\n", i + 1, format_timestamp_srt(c.start), format_timestamp_srt(c.end), c.text));
    }
    out
}

/// Write cues as WebVTT (.vtt) text.
pub fn to_vtt(cues: &[Cue]) -> String {
    let mut out = String::from("WEBVTT\n\n");
    for (i, c) in cues.iter().enumerate() {
        if let Some(id) = &c.id {
            out.push_str(id);
            out.push('\n');
        } else {
            let _ = i;
        }
        out.push_str(&format!("{} --> {}", format_timestamp(c.start), format_timestamp(c.end)));
        if let Some(settings) = &c.settings {
            out.push(' ');
            out.push_str(settings);
        }
        out.push('\n');
        out.push_str(&c.text);
        out.push_str("\n\n");
    }
    out
}

/// Shift every cue by `offset` seconds (e.g. to place a caption track under an
/// episode made of several shots).
pub fn shift(cues: &[Cue], offset: f64) -> Vec<Cue> {
    cues.iter()
        .map(|c| Cue { start: c.start + offset, end: c.end + offset, ..c.clone() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_parse_and_format_round_trip() {
        assert_eq!(parse_timestamp("00:00:01.500"), Some(1.5));
        assert_eq!(parse_timestamp("00:01,250"), Some(1.25));
        assert_eq!(parse_timestamp("1:02:03.250"), Some(3723.25));
        assert_eq!(format_timestamp(3723.25), "01:02:03.250");
        assert_eq!(format_timestamp_srt(1.5), "00:00:01,500");
    }

    #[test]
    fn srt_parses_with_index_blank_lines_and_comma_ms() {
        let srt = "\u{feff}1\r\n00:00:00,500 --> 00:00:02,000\r\nGlow up in 3 steps\r\n\r\n2\r\n00:00:02,000 --> 00:00:04,000\r\nLine one\r\nLine two\r\n";
        let c = parse(srt);
        assert_eq!(c.len(), 2);
        assert_eq!(c.cues[0].text, "Glow up in 3 steps");
        assert!((c.cues[0].start - 0.5).abs() < 1e-9);
        assert_eq!(c.cues[1].text, "Line one\nLine two");
    }

    #[test]
    fn vtt_keeps_ids_and_settings() {
        let vtt = "WEBVTT\n\nintro\n00:00:01.000 --> 00:00:02.500 align:start position:10%\nHello there\n\nNOTE a comment\n";
        let c = parse(vtt);
        assert_eq!(c.len(), 1);
        assert_eq!(c.cues[0].id.as_deref(), Some("intro"));
        assert_eq!(c.cues[0].settings.as_deref(), Some("align:start position:10%"));
        assert_eq!(to_vtt(&c.cues), vtt.replace("NOTE a comment\n", ""));
    }

    #[test]
    fn srt_write_round_trips() {
        let cues = vec![Cue { start: 0.5, end: 2.0, text: "hello\nworld".into(), id: None, settings: None }];
        let srt = to_srt(&cues);
        assert!(srt.starts_with("1\n00:00:00,500 --> 00:00:02,000\nhello\nworld"));
        let back = parse(&srt);
        assert_eq!(back.cues, cues);
    }

    #[test]
    fn invalid_or_empty_cues_are_dropped_by_normalized() {
        let c = Captions { cues: vec![Cue { start: 2.0, end: 1.0, text: "bad".into(), id: None, settings: None }, Cue { start: 1.0, end: 2.0, text: "ok".into(), id: None, settings: None }] };
        let n = c.normalized();
        assert_eq!(n.len(), 1);
        assert_eq!(n.cues[0].text, "ok");
    }

    #[test]
    fn shift_moves_cues() {
        let cues = vec![Cue { start: 1.0, end: 2.0, text: "x".into(), id: None, settings: None }];
        let s = shift(&cues, 5.0);
        assert_eq!(s[0].start, 6.0);
    }
}
