//! Editing capabilities: captions, colour grading, deterministic image
//! adjustments, edit-list assembly, probing and trimming.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Ctx, Effect, Outcome, Plan, Registry, Result, Tier, TroupeError};

use crate::captions::{self, Cue};
use crate::media;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ParseCaptionsArgs {
    /// The caption text (SubRip or WebVTT).
    pub text: Option<String>,
    /// A caption file path to read instead of inline text.
    pub file: Option<String>,
    /// Write a parsed copy to the outputs folder as `.srt` or `.vtt`.
    pub save_as: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct WriteCaptionsArgs {
    /// The cues: `[{start, end, text}]` (seconds).
    pub cues: Option<Vec<Cue>>,
    /// Read cues from an existing caption file.
    pub file: Option<String>,
    /// `srt` or `vtt`.
    pub format: Option<String>,
    /// Output path (defaults to the outputs folder).
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BurnCaptionsArgs {
    /// The video path.
    pub video: String,
    /// The caption file (SRT/VTT).
    pub captions: String,
    /// Output path.
    pub output: Option<String>,
    /// Optional vertical size like `1080x1920` (the video is fit into it first).
    pub canvas: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GradeArgs {
    /// The input video or image path.
    pub input: String,
    /// Preset name (warm, cool, cinematic, vintage, teal-orange, bw, vivid, noir, film-grain, vignette, dreamy).
    pub preset: Option<String>,
    /// Optional free-form ffmpeg video filter string overriding the preset.
    pub filter: Option<String>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AdjustArgs {
    /// The input image path.
    pub input: String,
    /// Brightness -1..1 (0 = unchanged).
    pub brightness: Option<f64>,
    /// Contrast (1 = unchanged).
    pub contrast: Option<f64>,
    /// Saturation (1 = unchanged).
    pub saturation: Option<f64>,
    /// Gamma (1 = unchanged).
    pub gamma: Option<f64>,
    /// Hue rotation in degrees.
    pub hue: Option<f64>,
    /// Sharpen amount (0 = off, 0.5-2 typical).
    pub sharpen: Option<f64>,
    /// Gaussian blur sigma in pixels.
    pub blur: Option<f64>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ImageTransformArgs {
    /// The input image path.
    pub input: String,
    /// Transform: `rotate-90`, `rotate-180`, `rotate-270`, `flip-h`, `flip-v`.
    pub transform: String,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CropArgs {
    /// The input image path.
    pub input: String,
    /// Crop width in pixels.
    pub width: Option<u32>,
    /// Crop height in pixels.
    pub height: Option<u32>,
    /// Target aspect ratio (center-crop), e.g. `9:16`.
    pub aspect: Option<String>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ResizeArgs {
    /// The input image path.
    pub input: String,
    /// Target width in pixels.
    pub width: u32,
    /// Target height in pixels.
    pub height: u32,
    /// Pad to exact size instead of fitting inside it.
    pub pad: Option<bool>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ConcatArgs {
    /// The clips or images in order.
    pub inputs: Vec<String>,
    /// Crossfade transition seconds between clips (0 = hard cuts).
    pub transition_s: Option<f64>,
    /// Output width (default 1080).
    pub width: Option<u32>,
    /// Output height (default 1920).
    pub height: Option<u32>,
    /// Optional output path.
    pub output: Option<String>,
    /// Optional audio track to mux (e.g. a narration over the sequence).
    pub audio: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProbeArgs {
    /// The media path.
    pub input: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TrimArgs {
    /// The input video path.
    pub input: String,
    /// Start time in seconds.
    pub start: Option<f64>,
    /// End time in seconds.
    pub end: Option<f64>,
    /// Output path.
    pub output: Option<String>,
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<ParseCaptionsArgs>("captions.parse", "Parse an SRT or VTT caption file")
        .description("Parses SubRip or WebVTT captions into timed cues. Forgiving: BOM, CRLF, comma or dot milliseconds, missing indexes.")
        .group("captions")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, _| Ok(Plan::new("Parse captions")),
            |ctx, a| {
                let text = match (&a.text, &a.file) {
                    (Some(t), _) => t.clone(),
                    (None, Some(f)) => std::fs::read_to_string(f).map_err(|e| TroupeError::invalid(format!("cannot read `{f}`: {e}")))?,
                    _ => return Err(TroupeError::invalid("give `text` or `file`")),
                };
                let c = captions::parse(&text).normalized();
                let mut saved = None;
                if let Some(path) = &a.save_as {
                    let fmt = path.rsplit('.').next().unwrap_or("srt").to_lowercase();
                    let body = if fmt == "vtt" { captions::to_vtt(&c.cues) } else { captions::to_srt(&c.cues) };
                    std::fs::write(path, body).map_err(|e| TroupeError::invalid(e.to_string()))?;
                    saved = Some(path.clone());
                }
                Ok(Outcome::with_data(format!("{} cue(s)", c.len()), json!({"cues": c.cues, "saved": saved})))
            },
        )?;

    registry
        .define::<WriteCaptionsArgs>("captions.write", "Write captions as SRT or VTT")
        .description("Writes timed cues (or an existing caption file) to a caption file: SubRip by default, WebVTT with format `vtt`.")
        .group("captions")
        .tier(Tier::Write)
        .effect(Effect::Write)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Write captions as {}", a.format.clone().unwrap_or_else(|| "srt".into())))),
            |ctx, a| {
                let cues: Vec<Cue> = if let Some(c) = &a.cues {
                    c.clone()
                } else if let Some(f) = &a.file {
                    captions::parse(&std::fs::read_to_string(f).map_err(|e| TroupeError::invalid(e.to_string()))?).cues
                } else {
                    return Err(TroupeError::invalid("give `cues` or `file`"));
                };
                let format = a.format.clone().unwrap_or_else(|| "srt".into()).to_lowercase();
                let (ext, body) = if format == "vtt" { ("vtt", captions::to_vtt(&cues)) } else { ("srt", captions::to_srt(&cues)) };
                let output = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("captions_{}", uuid::Uuid::new_v4().simple()), ext));
                if let Some(parent) = std::path::Path::new(&output).parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(&output, &body).map_err(|e| TroupeError::invalid(e.to_string()))?;
                Ok(Outcome::with_data(format!("wrote {} cue(s) to {output}", cues.len()), json!({"path": output, "format": format, "cues": cues.len()})))
            },
        )?;

    registry
        .define::<BurnCaptionsArgs>("captions.burn", "Burn a caption file into a video")
        .description("Burns timed captions from an SRT/VTT file into a video. The video is fit into the canvas (default 1080x1920) first.")
        .group("captions")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Burn captions into a video")),
            |ctx, a| {
                media::require_file(&a.video)?;
                media::require_file(&a.captions)?;
                let (w, h) = parse_canvas(a.canvas.as_deref().unwrap_or("1080x1920"));
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("captioned_{}", uuid::Uuid::new_v4().simple()), "mp4"));
                let sub = escape_filter_path(&a.captions);
                let vf = format!(
                    "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,subtitles='{sub}':force_style='Fontsize=12,PrimaryColour=&H00FFFFFF,OutlineColour=&H80000000,BorderStyle=3,Outline=1,Shadow=0,MarginV=80,Alignment=2'"
                );
                media::ffmpeg(&["-i".into(), a.video.clone(), "-vf".into(), vf, "-c:v".into(), "libx264".into(), "-pix_fmt".into(), "yuv420p".into(), "-c:a".into(), "copy".into(), out.clone()])?;
                Ok(Outcome::with_data(format!("captions burned into {out}"), json!({"path": out})))
            },
        )?;

    registry
        .define::<GradeArgs>("video.grade", "Colour-grade a video or image with a preset")
        .description("Applies a colour grade preset (warm, cool, cinematic, vintage, teal-orange, bw, vivid, noir, film-grain, vignette, dreamy) to a video or a still, or a raw ffmpeg filter.")
        .group("edit")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Grade {} with `{}`", a.input, a.preset.clone().unwrap_or_else(|| "custom".into())))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let filter = match (&a.filter, &a.preset) {
                    (Some(f), _) => f.clone(),
                    (None, Some(p)) => media::grade_preset(p).ok_or_else(|| TroupeError::invalid(format!("unknown grade preset `{p}`; try: {}", media::grade_preset_names().join(", "))))?.to_string(),
                    _ => return Err(TroupeError::invalid("give `preset` or `filter`")),
                };
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("graded_{}", uuid::Uuid::new_v4().simple()), "mp4"));
                let is_image = is_image_path(&a.input);
                if is_image {
                    media::ffmpeg(&["-i".into(), a.input.clone(), "-vf".into(), filter.clone(), out.clone()])?;
                } else {
                    media::ffmpeg(&["-i".into(), a.input.clone(), "-vf".into(), filter.clone(), "-c:v".into(), "libx264".into(), "-pix_fmt".into(), "yuv420p".into(), "-c:a".into(), "copy".into(), out.clone()])?;
                }
                Ok(Outcome::with_data(format!("graded {}", out), json!({"path": out, "preset": a.preset, "filter": filter})))
            },
        )?;

    registry
        .define::<AdjustArgs>("image.adjust", "Adjust an image's brightness, contrast, saturation, gamma, hue, sharpen or blur")
        .description("Deterministic image adjustments with ffmpeg — no model call, no credits. Brightness -1..1, contrast/saturation/gamma around 1.0, hue degrees, sharpen 0.1-5, blur sigma px.")
        .group("image")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Adjust an image")),
            |ctx, a| {
                media::require_file(&a.input)?;
                let filter = media::adjust_filter(a.brightness, a.contrast, a.saturation, a.gamma, a.hue, a.sharpen, a.blur);
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("adjusted_{}", uuid::Uuid::new_v4().simple()), "png"));
                media::ffmpeg(&["-i".into(), a.input.clone(), "-vf".into(), filter.clone(), out.clone()])?;
                Ok(Outcome::with_data(format!("adjusted {out}"), json!({"path": out, "filter": filter})))
            },
        )?;

    registry
        .define::<ImageTransformArgs>("image.transform", "Rotate or flip an image")
        .description("Rotates (90/180/270) or flips (horizontal/vertical) an image.")
        .group("image")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("{} {}", a.transform, a.input))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let filter = media::transform_filter(&a.transform)?;
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("transformed_{}", uuid::Uuid::new_v4().simple()), "png"));
                media::ffmpeg(&["-i".into(), a.input.clone(), "-vf".into(), filter, out.clone()])?;
                Ok(Outcome::with_data(format!("transformed {out}"), json!({"path": out})))
            },
        )?;

    registry
        .define::<CropArgs>("image.crop", "Crop an image to pixels or an aspect ratio")
        .description("Center-crops an image to width x height pixels, or to an aspect ratio like 9:16 (portrait), 1:1 (square), 16:9.")
        .group("image")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Crop an image")),
            |ctx, a| {
                media::require_file(&a.input)?;
                let filter = media::crop_filter(0, 0, a.width, a.height, a.aspect.as_deref())?;
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("cropped_{}", uuid::Uuid::new_v4().simple()), "png"));
                media::ffmpeg(&["-i".into(), a.input.clone(), "-vf".into(), filter.clone(), out.clone()])?;
                Ok(Outcome::with_data(format!("cropped {out}"), json!({"path": out, "filter": filter})))
            },
        )?;

    registry
        .define::<ResizeArgs>("image.resize", "Resize an image")
        .description("Scales an image to fit a target width and height, optionally padding to the exact size.")
        .group("image")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Resize to {}x{}", a.width, a.height))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let filter = media::resize_filter(a.width, a.height, a.pad.unwrap_or(false));
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("resized_{}", uuid::Uuid::new_v4().simple()), "png"));
                media::ffmpeg(&["-i".into(), a.input.clone(), "-vf".into(), filter.clone(), out.clone()])?;
                Ok(Outcome::with_data(format!("resized {out}"), json!({"path": out, "width": a.width, "height": a.height})))
            },
        )?;

    registry
        .define::<ProbeArgs>("video.probe", "Probe a media file")
        .description("Reports format, duration, resolution, codecs and streams with ffprobe. Costs nothing.")
        .group("media")
        .tier(Tier::Read)
        .effect(Effect::Read)
        .agent_safe()
        .idempotent()
        .handlers(
            |_, a| Ok(Plan::new(format!("Probe {}", a.input))),
            |_, a| {
                let v = media::probe(&a.input)?;
                Ok(Outcome::with_data("probed", v))
            },
        )?;

    registry
        .define::<TrimArgs>("video.trim", "Trim a video to a start/end time")
        .description("Cuts a video between `start` and `end` seconds.")
        .group("edit")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, _| Ok(Plan::new("Trim a video")),
            |ctx, a| {
                media::require_file(&a.input)?;
                let start = a.start.unwrap_or(0.0);
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("trimmed_{}", uuid::Uuid::new_v4().simple()), "mp4"));
                let mut args: Vec<String> = vec!["-i".into(), a.input.clone(), "-ss".into(), format!("{start:.3}")];
                if let Some(e) = a.end {
                    args.push("-to".into());
                    args.push(format!("{e:.3}"));
                }
                args.extend(["-c:v".into(), "libx264".into(), "-pix_fmt".into(), "yuv420p".into(), "-c:a".into(), "aac".into(), "-avoid_negative_ts".into(), "make_zero".into(), out.clone()]);
                media::ffmpeg(&args)?;
                Ok(Outcome::with_data(format!("trimmed {out}"), json!({"path": out})))
            },
        )?;

    registry
        .define::<ConcatArgs>("video.concat", "Assemble clips into one video (edit list)")
        .description("Joins clips or stills in order into one video with an optional crossfade between them, fit to a canvas (default 1080x1920), optionally muxing a narration audio track.")
        .group("edit")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Assemble {} clip(s)", a.inputs.len()))),
            |ctx, a| {
                if a.inputs.is_empty() {
                    return Err(TroupeError::invalid("give at least one input"));
                }
                for i in &a.inputs {
                    media::require_file(i)?;
                }
                if let Some(au) = &a.audio {
                    media::require_file(au)?;
                }
                let w = a.width.unwrap_or(1080);
                let h = a.height.unwrap_or(1920);
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("edit_{}", uuid::Uuid::new_v4().simple()), "mp4"));

                // Probe each input for its duration, so the xfade offsets are right.
                let mut durations = Vec::new();
                let mut is_still = Vec::new();
                for i in &a.inputs {
                    let p = media::probe(i)?;
                    let dur = p.pointer("/format/duration").and_then(Value::as_str).and_then(|s| s.parse::<f64>().ok()).unwrap_or(2.5);
                    durations.push(if is_image_path(i) { 2.5 } else { dur });
                    is_still.push(is_image_path(i));
                }
                // Clamp the transition to be shorter than the shortest clip, as
                // concat_filter does, so xfade offsets and reported duration agree.
                let shortest = durations.iter().cloned().fold(f64::INFINITY, f64::min).max(0.01);
                let transition = a.transition_s.unwrap_or(0.0).min(shortest * 0.9).max(0.0);
                let (mut filter, label, _) = media::concat_filter(&durations, transition);

                // fit each stream to the canvas first
                let mut pre = String::new();
                for (i, still) in is_still.iter().enumerate() {
                    let fit = format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1");
                    if transition > 0.0 || durations.len() > 1 {
                        pre.push_str(&format!("[{i}:v]{fit},format=yuv420p,fps=30[sv{i}];"));
                    }
                    let _ = still;
                }
                // Replace the raw inputs in the concat filter with the fitted labels when we have >1 input.
                if durations.len() > 1 {
                    let n = durations.len();
                    if transition <= 0.0 {
                        let inputs: String = (0..n).map(|i| format!("[sv{i}]")).collect();
                        filter = format!("{inputs}concat=n={n}:v=1:a=0[vout]");
                    } else {
                        let mut f = String::new();
                        let mut acc = durations[0];
                        let mut prev = "sv0".to_string();
                        for i in 1..n {
                            let offset = (acc - transition).max(0.0);
                            let o = if i == n - 1 { "vout".to_string() } else { format!("vx{i}") };
                            f.push_str(&format!("[{prev}][sv{i}]xfade=transition=fade:duration={transition}:offset={offset:.3}[{o}];"));
                            prev = o;
                            acc += durations[i] - transition;
                        }
                        f.pop();
                        filter = f;
                    }
                    filter = format!("{pre}{filter}");
                } else {
                    // single input: just fit
                    filter = format!("[0:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1[vout]");
                }

                let mut args: Vec<String> = Vec::new();
                if is_still.iter().any(|s| *s) {
                    // Loop the stills so they last 2.5s each.
                    for (i, s) in is_still.iter().enumerate() {
                        if *s {
                            args.extend(["-loop".into(), "1".into(), "-t".into(), "2.5".into()]);
                        }
                        args.extend(["-i".into(), a.inputs[i].clone()]);
                    }
                } else {
                    for i in &a.inputs {
                        args.extend(["-i".into(), i.clone()]);
                    }
                }
                if let Some(au) = &a.audio {
                    args.extend(["-i".into(), au.clone()]);
                }
                args.extend(["-filter_complex".into(), filter.clone(), "-map".into(), label.clone()]);
                if a.audio.is_some() {
                    let idx = a.inputs.len();
                    args.extend(["-map".into(), format!("{idx}:a:0"), "-shortest".into()]);
                }
                args.extend(["-c:v".into(), "libx264".into(), "-pix_fmt".into(), "yuv420p".into()]);
                if a.audio.is_some() {
                    args.extend(["-c:a".into(), "aac".into()]);
                }
                args.push(out.clone());
                media::ffmpeg(&args)?;
                Ok(Outcome::with_data(format!("assembled {} clip(s) into {out}", a.inputs.len()), json!({"path": out, "clips": a.inputs.len(), "transition_s": transition})))
            },
        )?;

    crate::enhance::register(registry)?;
    Ok(())
}

/// Whether a path looks like a video (as opposed to a still).
pub(crate) fn is_video_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.ends_with(".mp4") || lower.ends_with(".mov") || lower.ends_with(".mkv") || lower.ends_with(".webm") || lower.ends_with(".avi")
}

fn is_image_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".bmp", ".gif"].iter().any(|ext| lower.ends_with(ext))
}

fn parse_canvas(s: &str) -> (u32, u32) {
    let lower = s.to_lowercase();
    let parts: Vec<&str> = lower.split('x').collect();
    if parts.len() == 2 {
        if let (Ok(w), Ok(h)) = (parts[0].parse(), parts[1].parse()) {
            return (w, h);
        }
    }
    (1080, 1920)
}

/// Escape a path for the ffmpeg subtitles filter (Windows drive colon and backslashes).
fn escape_filter_path(path: &str) -> String {
    path.replace('\\', "/").replace(':', "\\:")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_parses_and_defaults() {
        assert_eq!(parse_canvas("1080x1920"), (1080, 1920));
        assert_eq!(parse_canvas("bogus"), (1080, 1920));
    }

    #[test]
    fn image_extensions_are_recognised() {
        assert!(is_image_path("a.PNG"));
        assert!(is_image_path("b.webp"));
        assert!(!is_image_path("clip.mp4"));
    }
}
