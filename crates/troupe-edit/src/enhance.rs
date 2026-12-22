//! Finishing tools ported from the two reference editors.
//!
//! From **FilmCraft**: tonal curves, white balance, audio loudness normalisation
//! (ITU-R BS.1770 / EBU R128, two-pass), audio mixing, voice-over ducking of a
//! music bed, tempo change, video speed change and a compositing watermark.
//! From **PhotoCraft**: adjustment-layer style tone work (curves, channel mixer,
//! white balance), Reduce Noise (denoise), perspective keystone correction and
//! pixelate.
//!
//! Every operation is deterministic, runs local ffmpeg through argv (never a
//! shell) and costs nothing remote. The model-based creative tools stay in
//! `troupe-media` (`image.edit`, `image.effects`, ...): the split is the one
//! the reference editors taught — generative work is a model call, finishing
//! is arithmetic.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Effect, Outcome, Plan, Registry, Result, Tier, TroupeError};

use crate::media;

// ---- argument structs ------------------------------------------------------

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CurvesArgs {
    /// The input image (or video) path.
    pub input: String,
    /// A named preset from the curves filter: `none`, `color_negative`, `cross_process`,
    /// `darker`, `increase_contrast`, `lighter`, `linear_contrast`, `medium_contrast`,
    /// `negative`, `stronger_contrast`.
    pub preset: Option<String>,
    /// Master curve points, e.g. `"0/0 0.5/0.42 1/1"` (x/y in 0..1, increasing).
    pub master: Option<String>,
    /// Red channel points, same syntax as `master`.
    pub red: Option<String>,
    /// Green channel points.
    pub green: Option<String>,
    /// Blue channel points.
    pub blue: Option<String>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct WhiteBalanceArgs {
    /// The input image path.
    pub input: String,
    /// Colour temperature in Kelvin: 1000-40000, 6500 is neutral; higher is warmer.
    pub temperature: Option<f64>,
    /// Green-magenta tint, -1..1 (positive adds magenta, negative adds green). 0 is neutral.
    pub tint: Option<f64>,
    /// Mix with the unfiltered image, 0..1 (default 1).
    pub mix: Option<f64>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DenoiseArgs {
    /// The input image (or video) path.
    pub input: String,
    /// Strength 0.5-10 (default 3): maps onto hqdn3d's luma/chroma spatial and temporal amounts.
    pub strength: Option<f64>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PerspectiveArgs {
    /// The input image path.
    pub input: String,
    /// Inset of the top-left/top-right corners in pixels (positive pulls the top edge inward).
    pub top: Option<f64>,
    /// Inset of the bottom corners in pixels (positive pulls the bottom edge inward).
    pub bottom: Option<f64>,
    /// Inset of the left corners in pixels.
    pub left: Option<f64>,
    /// Inset of the right corners in pixels.
    pub right: Option<f64>,
    /// Interpolation: `linear` (default) or `cubic`.
    pub interpolation: Option<String>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PixelateArgs {
    /// The input image (or video) path.
    pub input: String,
    /// Block width in pixels, 1-1024 (default 16).
    pub width: Option<u32>,
    /// Block height in pixels, 1-1024 (defaults to width).
    pub height: Option<u32>,
    /// Averaging inside a block: `avg` (default), `min` or `max`.
    pub mode: Option<String>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ChannelMixerArgs {
    /// The input image path.
    pub input: String,
    /// Red output as [from red, from green, from blue] multipliers, e.g. [1.0, 0.0, 0.0].
    pub red: Option<Vec<f64>>,
    /// Green output as [from red, from green, from blue].
    pub green: Option<Vec<f64>>,
    /// Blue output as [from red, from green, from blue].
    pub blue: Option<Vec<f64>>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct LoudnessArgs {
    /// The input audio path (wav, mp3, m4a, ...).
    pub input: String,
    /// Target integrated loudness in LUFS (default -14; broadcast is -16 / -23).
    pub target_lufs: Option<f64>,
    /// True-peak ceiling in dBTP (default -1.5).
    pub true_peak: Option<f64>,
    /// Loudness range target in LU (default 11).
    pub lra: Option<f64>,
    /// Output path; the extension picks the codec (wav, mp3, m4a).
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MixArgs {
    /// Tracks to mix, in order. At least two.
    pub inputs: Vec<MixTrack>,
    /// Output audio path; extension picks the codec (wav, mp3, m4a).
    pub output: Option<String>,
    /// Trim the result to this many seconds; omitted keeps the longest track.
    pub duration: Option<f64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MixTrack {
    /// Audio file path.
    pub path: String,
    /// Linear gain: 1.0 = unchanged, 0.5 = -6 dB (default 1.0).
    pub volume: Option<f64>,
    /// Delay before this track starts, in milliseconds (default 0).
    pub delay_ms: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DuckArgs {
    /// The bed: music or ambience.
    pub music: String,
    /// The key: the voice-over to duck under.
    pub voice: String,
    /// Sidechain threshold (0.0010-1.0; default 0.05). Lower means the music ducks sooner.
    pub threshold: Option<f64>,
    /// Compression ratio (1-20; default 8).
    pub ratio: Option<f64>,
    /// Attack in ms (default 20).
    pub attack: Option<f64>,
    /// Release in ms (default 300).
    pub release: Option<f64>,
    /// Music bed gain before ducking (default 1.0).
    pub music_volume: Option<f64>,
    /// Output audio path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TempoArgs {
    /// The input audio path.
    pub input: String,
    /// Speed factor: 1.0 unchanged, 2.0 double speed (pitch preserved). Range 0.5-4.0.
    pub speed: Option<f64>,
    /// Output audio path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SpeedArgs {
    /// The input video path.
    pub input: String,
    /// Speed factor: 1.0 unchanged, 2.0 twice as fast, 0.5 half speed. Range 0.25-4.0.
    pub speed: Option<f64>,
    /// Keep the audio and time-stretch it with the picture (default true when the clip has audio).
    pub keep_audio: Option<bool>,
    /// Output path.
    pub output: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OverlayArgs {
    /// The base image or video.
    pub input: String,
    /// The overlay image (PNG with alpha, or JPG/PNG without alpha); or a path with transparency.
    pub overlay: String,
    /// X position: a number, or an expression over `W`/`w` (base/overlay width) and `H`/`h`.
    /// Default `W-w-40` (bottom-right with a 40 px margin).
    pub x: Option<String>,
    /// Y position expression; default `H-h-40`.
    pub y: Option<String>,
    /// Opacity of the overlay, 0-1 (default 1).
    pub opacity: Option<f64>,
    /// Scale the overlay to this fraction of the base width, 0.01-1.0 (default: native size).
    pub scale: Option<f64>,
    /// Output path.
    pub output: Option<String>,
}

// ---- filter builders (pure; unit-tested) -----------------------------------

fn fnum(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Validate a curve expression: points `x/y` in 0..1, increasing x, at least two points.
pub fn validate_curve(points: &str) -> std::result::Result<(), String> {
    let mut prev_x = -1.0_f64;
    let mut count = 0;
    for tok in points.split_whitespace() {
        let (x, y) = tok.split_once('/').ok_or_else(|| format!("curve point `{tok}` is not `x/y`"))?;
        let x: f64 = x.parse().map_err(|_| format!("curve point `{tok}` has a non-numeric x"))?;
        let y: f64 = y.parse().map_err(|_| format!("curve point `{tok}` has a non-numeric y"))?;
        if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
            return Err(format!("curve point `{tok}` must be in 0..1"));
        }
        if x <= prev_x {
            return Err(format!("curve points must be strictly increasing in x (at `{tok}`)"));
        }
        prev_x = x;
        count += 1;
    }
    if count < 2 {
        return Err("a curve needs at least two points, e.g. `0/0 0.5/0.45 1/1`".into());
    }
    Ok(())
}

const CURVE_PRESETS: &[&str] = &["none", "color_negative", "cross_process", "darker", "increase_contrast", "lighter", "linear_contrast", "medium_contrast", "negative", "stronger_contrast"];

pub fn curves_filter(preset: Option<&str>, master: Option<&str>, red: Option<&str>, green: Option<&str>, blue: Option<&str>) -> std::result::Result<String, String> {
    let mut parts: Vec<String> = Vec::new();
    if let Some(p) = preset {
        let p = p.to_lowercase().replace('-', "_");
        if !CURVE_PRESETS.contains(&p.as_str()) {
            return Err(format!("unknown curves preset `{p}`; use one of {}", CURVE_PRESETS.join(", ")));
        }
        if p != "none" {
            parts.push(format!("preset={p}"));
        }
    }
    for (name, value) in [("master", master), ("red", red), ("green", green), ("blue", blue)] {
        if let Some(v) = value {
            validate_curve(v)?;
            if v.contains('\'') || v.contains(':') || v.contains(',') {
                return Err(format!("curve `{name}` contains a character that would need filter escaping; use space-separated x/y points only"));
            }
            parts.push(format!("{name}='{v}'"));
        }
    }
    if parts.is_empty() {
        return Err("give a preset, or at least one of master/red/green/blue".into());
    }
    Ok(format!("curves={}", parts.join(":")))
}

pub fn white_balance_filter(temperature: Option<f64>, tint: Option<f64>, mix: Option<f64>) -> std::result::Result<String, String> {
    let temp = temperature.unwrap_or(6500.0);
    if !(1000.0..=40000.0).contains(&temp) {
        return Err("temperature must be between 1000 and 40000 Kelvin".into());
    }
    let mix = mix.unwrap_or(1.0);
    if !(0.0..=1.0).contains(&mix) {
        return Err("mix must be between 0 and 1".into());
    }
    let mut parts: Vec<String> = Vec::new();
    if temperature.is_some() {
        parts.push(format!("colortemperature=temperature={}:mix={}:pl=1", fnum(temp), fnum(mix)));
    }
    if let Some(t) = tint {
        if !(-1.0..=1.0).contains(&t) {
            return Err("tint must be between -1 and 1".into());
        }
        // Positive tint pushes green toward magenta: lower green in shadows/mids/highlights
        // and lift red and blue slightly in the midtones. ffmpeg colorbalance option
        // names: r/g/b × s (shadows), m (midtones), h (highlights).
        let gm = -t * 0.5;
        let lift = t * 0.25;
        parts.push(format!("colorbalance=gm={}:gs={}:gh={}:rm={}:bm={}", fnum(gm), fnum(gm * 0.5), fnum(gm * 0.5), fnum(lift), fnum(lift)));
    }
    if parts.is_empty() {
        return Err("give a temperature and/or a tint".into());
    }
    Ok(parts.join(","))
}

pub fn denoise_filter(strength: Option<f64>) -> std::result::Result<String, String> {
    let s = strength.unwrap_or(3.0);
    if !(0.5..=10.0).contains(&s) {
        return Err("strength must be between 0.5 and 10".into());
    }
    // hqdn3d=luma_spatial:chroma_spatial:luma_tmp:chroma_tmp. Temporal strength is
    // kept modest so a still does not smear and a clip keeps motion.
    let ls = s * 0.8;
    let cs = s;
    let lt = s * 0.6;
    let ct = s * 0.7;
    Ok(format!("hqdn3d={}:{}:{}:{}", fnum(ls), fnum(cs), fnum(lt), fnum(ct)))
}

/// Build the perspective filter for a source of `w` x `h`.
pub fn perspective_filter(w: u32, h: u32, top: f64, bottom: f64, left: f64, right: f64, interpolation: Option<&str>)-> std::result::Result<String, String> {
    let interp = interpolation.unwrap_or("linear").to_lowercase();
    if interp != "linear" && interp != "cubic" {
        return Err("interpolation must be `linear` or `cubic`".into());
    }
    let max_in = 0.4;
    let wf = w as f64;
    let hf = h as f64;
    for (name, v) in [("top", top), ("bottom", bottom), ("left", left), ("right", right)] {
        if v < 0.0 {
            return Err(format!("`{name}` inset cannot be negative"));
        }
        if v > 0.0 && v > 0.5 * wf.min(hf) * max_in * 2.0 && (v > max_in * wf.min(hf)) {
            return Err(format!("`{name}` inset of {v} px is too large for a {w}x{h} image (max 40% of the shorter side)"));
        }
    }
    let (x0, y0) = (left, top);
    let (x1, y1) = (wf - 1.0 - right, top);
    let (x2, y2) = (left, hf - 1.0 - bottom);
    let (x3, y3) = (wf - 1.0 - right, hf - 1.0 - bottom);
    if x1 <= x0 + 1.0 || x3 <= x2 + 1.0 || y2 <= y0 + 1.0 || y3 <= y1 + 1.0 {
        return Err("the corner insets leave no image area".into());
    }
    Ok(format!(
        "perspective=x0={}:y0={}:x1={}:y1={}:x2={}:y2={}:x3={}:y3={}:interpolation={interp}:sense=source",
        fnum(x0), fnum(y0), fnum(x1), fnum(y1), fnum(x2), fnum(y2), fnum(x3), fnum(y3)
    ))
}

pub fn pixelate_filter(width: Option<u32>, height: Option<u32>, mode: Option<&str>) -> std::result::Result<String, String> {
    let w = width.unwrap_or(16);
    let h = height.unwrap_or(w);
    if !(1..=1024).contains(&w) || !(1..=1024).contains(&h) {
        return Err("pixelate width and height must be between 1 and 1024".into());
    }
    let m = mode.unwrap_or("avg").to_lowercase();
    if !matches!(m.as_str(), "avg" | "min" | "max") {
        return Err("pixelate mode must be avg, min or max".into());
    }
    Ok(format!("pixelize=width={w}:height={h}:mode={m}"))
}

pub fn channel_mixer_filter(red: &[f64], green: &[f64], blue: &[f64]) -> std::result::Result<String, String> {
    for v in red.iter().chain(green).chain(blue) {
        if !(-2.0..=2.0).contains(v) {
            return Err("channel mixer multipliers must be between -2 and 2".into());
        }
    }
    Ok(format!(
        "colorchannelmixer=rr={}:rg={}:rb={}:gr={}:gg={}:gb={}:br={}:bg={}:bb={}",
        fnum(red[0]), fnum(red[1]), fnum(red[2]),
        fnum(green[0]), fnum(green[1]), fnum(green[2]),
        fnum(blue[0]), fnum(blue[1]), fnum(blue[2]),
    ))
}

/// atempo accepts 0.5..2.0 per instance; chain instances for wider speeds.
pub fn atempo_chain(speed: f64) -> std::result::Result<String, String> {
    if !(0.25..=4.0).contains(&speed) {
        return Err("speed must be between 0.25 and 4.0".into());
    }
    let mut factors: Vec<f64> = Vec::new();
    let mut rem = speed;
    while rem > 2.0 {
        factors.push(2.0);
        rem /= 2.0;
    }
    while rem < 0.5 {
        factors.push(0.5);
        rem /= 0.5;
    }
    factors.push(rem);
    Ok(factors.iter().map(|f| format!("atempo={}", fnum(*f))).collect::<Vec<_>>().join(","))
}

fn audio_out_ext(output: &str) -> Option<&'static str> {
    let lower = output.to_lowercase();
    if lower.ends_with(".wav") {
        Some("wav")
    } else if lower.ends_with(".mp3") {
        Some("mp3")
    } else if lower.ends_with(".m4a") || lower.ends_with(".aac") || lower.ends_with(".mp4") {
        Some("m4a")
    } else {
        None
    }
}

fn audio_codec_args(ext: &str) -> Vec<String> {
    match ext {
        "wav" => vec!["-c:a".into(), "pcm_s16le".into()],
        "mp3" => vec!["-c:a".into(), "libmp3lame".into(), "-b:a".into(), "192k".into()],
        _ => vec!["-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()],
    }
}

fn parse_loudnorm_json(stderr: &str) -> Option<Value> {
    let start = stderr.find('{')?;
    let end = stderr.rfind('}')?;
    if end <= start {
        return None;
    }
    serde_json::from_str::<Value>(&stderr[start..=end]).ok()
}

fn probe_audio_has_stream(path: &str) -> bool {
    media::probe(path).ok().and_then(|p| p.get("streams").and_then(|s| s.as_array()).map(|a| a.iter().any(|st| st.get("codec_type").and_then(|c| c.as_str()) == Some("audio")))).unwrap_or(false)
}

// ---- registration ----------------------------------------------------------

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<CurvesArgs>("image.curves", "Apply a tone curve (master and per-channel) or a curves preset")
        .description("Deterministic tone shaping with ffmpeg's curves filter, like an adjustment-layer Curves: a named preset or master/red/green/blue point lists (`0/0 0.5/0.45 1/1`). Works on an image or a video. Costs nothing remote.")
        .group("image")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Apply curves to {}", a.input)).data(json!({"preset": a.preset}))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let filter = curves_filter(a.preset.as_deref(), a.master.as_deref(), a.red.as_deref(), a.green.as_deref(), a.blue.as_deref()).map_err(TroupeError::invalid)?;
                let default_ext = if crate::caps::is_video_path(&a.input) { "mp4" } else { "png" };
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("curves_{}", uuid::Uuid::new_v4().simple()), default_ext));
                media::ffmpeg(&["-i".into(), a.input.clone(), "-vf".into(), filter.clone(), out.clone()])?;
                Ok(Outcome::with_data(format!("curves applied: {out}"), json!({"path": out, "filter": filter})))
            },
        )?;

    registry
        .define::<WhiteBalanceArgs>("image.white_balance", "Shift an image's white balance (temperature and tint)")
        .description("Deterministic white balance with ffmpeg's colortemperature (Kelvin 1000-40000, 6500 neutral) and a green-magenta tint (-1..1). Like the Temperature/Tint sliders of a photo editor. Costs nothing remote.")
        .group("image")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("White balance {}", a.input))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let filter = white_balance_filter(a.temperature, a.tint, a.mix).map_err(TroupeError::invalid)?;
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("wb_{}", uuid::Uuid::new_v4().simple()), "png"));
                media::ffmpeg(&["-i".into(), a.input.clone(), "-vf".into(), filter.clone(), out.clone()])?;
                Ok(Outcome::with_data(format!("white balance applied: {out}"), json!({"path": out, "filter": filter, "temperature": a.temperature.unwrap_or(6500.0), "tint": a.tint.unwrap_or(0.0)})))
            },
        )?;

    registry
        .define::<DenoiseArgs>("image.denoise", "Reduce noise in an image or video")
        .description("Deterministic noise reduction with ffmpeg's hqdn3d filter (spatial + temporal), like a Reduce Noise pass. Strength 0.5-10 (default 3). Works on an image or a video. Costs nothing remote.")
        .group("image")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Denoise {}", a.input))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let filter = denoise_filter(a.strength).map_err(TroupeError::invalid)?;
                let default_ext = if crate::caps::is_video_path(&a.input) { "mp4" } else { "png" };
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("denoise_{}", uuid::Uuid::new_v4().simple()), default_ext));
                let mut args: Vec<String> = vec!["-i".into(), a.input.clone(), "-vf".into(), filter.clone()];
                if crate::caps::is_video_path(&a.input) {
                    args.extend(["-c:v".into(), "libx264".into(), "-pix_fmt".into(), "yuv420p".into(), "-c:a".into(), "copy".into()]);
                }
                args.push(out.clone());
                media::ffmpeg(&args)?;
                Ok(Outcome::with_data(format!("denoised: {out}"), json!({"path": out, "filter": filter})))
            },
        )?;

    registry
        .define::<PerspectiveArgs>("image.perspective", "Correct perspective (keystone) by insetting the four corners")
        .description("Deterministic perspective correction with ffmpeg's perspective filter: inset the top, bottom, left or right corners by pixels to square up a tilted shot. Interpolation linear or cubic. Costs nothing remote.")
        .group("image")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Perspective correction on {}", a.input))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let probe = media::probe(&a.input)?;
                let w = probe.pointer("/streams/0/width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let h = probe.pointer("/streams/0/height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                if w == 0 || h == 0 {
                    return Err(TroupeError::invalid("could not read the image dimensions"));
                }
                let filter = perspective_filter(w, h, a.top.unwrap_or(0.0), a.bottom.unwrap_or(0.0), a.left.unwrap_or(0.0), a.right.unwrap_or(0.0), a.interpolation.as_deref()).map_err(TroupeError::invalid)?;
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("perspective_{}", uuid::Uuid::new_v4().simple()), "png"));
                media::ffmpeg(&["-i".into(), a.input.clone(), "-vf".into(), filter.clone(), out.clone()])?;
                Ok(Outcome::with_data(format!("perspective corrected: {out}"), json!({"path": out, "filter": filter, "size": format!("{w}x{h}")})))
            },
        )?;

    registry
        .define::<PixelateArgs>("image.pixelate", "Pixelate an image or video")
        .description("Mosaic/pixelate with ffmpeg's pixelize filter: block width and height in pixels (1-1024, default 16), averaging avg/min/max. Costs nothing remote.")
        .group("image")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Pixelate {}", a.input))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let filter = pixelate_filter(a.width, a.height, a.mode.as_deref()).map_err(TroupeError::invalid)?;
                let default_ext = if crate::caps::is_video_path(&a.input) { "mp4" } else { "png" };
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("pixelate_{}", uuid::Uuid::new_v4().simple()), default_ext));
                media::ffmpeg(&["-i".into(), a.input.clone(), "-vf".into(), filter.clone(), out.clone()])?;
                Ok(Outcome::with_data(format!("pixelated: {out}"), json!({"path": out, "filter": filter})))
            },
        )?;

    registry
        .define::<ChannelMixerArgs>("image.channel_mixer", "Mix the red, green and blue channels (channel mixer)")
        .description("Deterministic channel mixer with ffmpeg's colorchannelmixer: each output channel is [from red, from green, from blue] multipliers, e.g. red [1,0,0] unchanged. A monochrome mix is red/green/blue all equal, e.g. [.3,.59,.11]. Costs nothing remote.")
        .group("image")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Channel mixer on {}", a.input))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let id = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
                let get = |v: &Option<Vec<f64>>, off: usize| -> std::result::Result<[f64; 3], String> {
                    match v {
                        None => Ok([id[off], id[off + 1], id[off + 2]]),
                        Some(xs) if xs.len() == 3 => Ok([xs[0], xs[1], xs[2]]),
                        Some(xs) => Err(format!("expected 3 multipliers, got {}", xs.len())),
                    }
                };
                let red = get(&a.red, 0).map_err(TroupeError::invalid)?;
                let green = get(&a.green, 3).map_err(TroupeError::invalid)?;
                let blue = get(&a.blue, 6).map_err(TroupeError::invalid)?;
                let filter = channel_mixer_filter(&red, &green, &blue).map_err(TroupeError::invalid)?;
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("mixer_{}", uuid::Uuid::new_v4().simple()), "png"));
                media::ffmpeg(&["-i".into(), a.input.clone(), "-vf".into(), filter.clone(), out.clone()])?;
                Ok(Outcome::with_data(format!("channel mix applied: {out}"), json!({"path": out, "filter": filter})))
            },
        )?;

    registry
        .define::<LoudnessArgs>("audio.loudness", "Normalise audio loudness to a target LUFS (two-pass EBU R128)")
        .description("Two-pass loudness normalisation to a target integrated loudness (default -14 LUFS, true peak -1.5 dBTP, LRA 11) with ffmpeg's loudnorm: the first pass measures, the second pass applies the measured values linearly. Reports the measured input loudness. Like FilmCraft's broadcast-standard loudness meters and normalise. Costs nothing remote.")
        .group("audio")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Normalise loudness of {} to {:.0} LUFS", a.input, a.target_lufs.unwrap_or(-14.0)))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let target = a.target_lufs.unwrap_or(-14.0);
                let tp = a.true_peak.unwrap_or(-1.5);
                let lra = a.lra.unwrap_or(11.0);
                if !(-40.0..=-5.0).contains(&target) {
                    return Err(TroupeError::invalid("target_lufs must be between -40 and -5"));
                }
                if !(0.0..=50.0).contains(&lra) {
                    return Err(TroupeError::invalid("lra must be between 0 and 50"));
                }
                // Pass 1: measure. loudnorm prints its JSON at info level, so this
                // pass runs ffmpeg with `-loglevel info` and reads stderr.
                let filter1 = format!("loudnorm=I={}:TP={}:LRA={}:print_format=json", fnum(target), fnum(tp), fnum(lra));
                let measure = std::process::Command::new("ffmpeg")
                    .args(["-hide_banner", "-loglevel", "info", "-nostats", "-i", &a.input, "-af", &filter1, "-f", "null", "-"])
                    .output()
                    .map_err(|e| TroupeError::provider(format!("cannot run ffmpeg: {e}")))?;
                if !measure.status.success() {
                    let stderr = String::from_utf8_lossy(&measure.stderr);
                    return Err(TroupeError::provider(format!("ffmpeg loudness measurement failed: {}", stderr.lines().rev().take(4).collect::<Vec<_>>().join(" | "))));
                }
                let stderr = String::from_utf8_lossy(&measure.stderr).to_string();
                let measured = parse_loudnorm_json(&stderr).ok_or_else(|| TroupeError::provider("loudnorm did not report its measurement"))?;
                let get = |k: &str| -> String {
                    measured.get(k).map(|v| match v {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    }).unwrap_or_else(|| "0".into())
                };
                let m_i = get("input_i");
                let m_tp = get("input_tp");
                let m_lra = get("input_lra");
                let m_thresh = get("input_thresh");
                let m_offset = get("target_offset");
                // Pass 2: apply linearly using the measurement.
                let filter2 = format!(
                    "loudnorm=I={}:TP={}:LRA={}:measured_I={m_i}:measured_TP={m_tp}:measured_LRA={m_lra}:measured_thresh={m_thresh}:offset={m_offset}:linear=true",
                    fnum(target), fnum(tp), fnum(lra)
                );
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("loud_{}", uuid::Uuid::new_v4().simple()), "m4a"));
                let ext = audio_out_ext(&out).ok_or_else(|| TroupeError::invalid("output extension must be .wav, .mp3 or .m4a"))?;
                let mut args: Vec<String> = vec!["-i".into(), a.input.clone(), "-af".into(), filter2.clone()];
                args.extend(audio_codec_args(ext));
                args.extend(["-ar".into(), "44100".into(), out.clone()]);
                media::ffmpeg(&args)?;
                Ok(Outcome::with_data(format!("normalised {out}"), json!({
                    "path": out, "target_lufs": target, "true_peak": tp, "lra": lra,
                    "measured": {"input_i": m_i, "input_tp": m_tp, "input_lra": m_lra, "input_thresh": m_thresh, "target_offset": m_offset},
                    "filter": filter2,
                })))
            },
        )?;

    registry
        .define::<MixArgs>("audio.mix", "Mix several audio tracks with per-track gain and delay")
        .description("Mix two or more audio files with linear gain and a start delay per track (ffmpeg amix/adelay), optionally trimmed to a duration. Like an audio mixer summing a voice-over, a music bed and an effect. Costs nothing remote.")
        .group("audio")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Mix {} audio track(s)", a.inputs.len()))),
            |ctx, a| {
                if a.inputs.len() < 2 {
                    return Err(TroupeError::invalid("audio.mix needs at least two inputs"));
                }
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("mix_{}", uuid::Uuid::new_v4().simple()), "m4a"));
                let ext = audio_out_ext(&out).ok_or_else(|| TroupeError::invalid("output extension must be .wav, .mp3 or .m4a"))?;
                let mut args: Vec<String> = Vec::new();
                let mut chain = String::new();
                for (i, t) in a.inputs.iter().enumerate() {
                    media::require_file(&t.path)?;
                    args.extend(["-i".into(), t.path.clone()]);
                    let vol = t.volume.unwrap_or(1.0);
                    if !(0.0..=4.0).contains(&vol) {
                        return Err(TroupeError::invalid(format!("track {i}: volume must be between 0 and 4")));
                    }
                    let delay = t.delay_ms.unwrap_or(0);
                    let mut f = format!("[{i}:a]aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo");
                    if (vol - 1.0).abs() > 1e-9 {
                        f.push_str(&format!(",volume={}", fnum(vol)));
                    }
                    if delay > 0 {
                        f.push_str(&format!(",adelay={delay}|{delay}"));
                    }
                    chain.push_str(&format!("{f}[a{i}];"));
                }
                let ins: String = (0..a.inputs.len()).map(|i| format!("[a{i}]")).collect();
                chain.push_str(&format!("{ins}amix=inputs={}:duration=longest:normalize=0", a.inputs.len()));
                if let Some(d) = a.duration {
                    if d <= 0.0 {
                        return Err(TroupeError::invalid("duration must be positive"));
                    }
                    chain.push_str(&format!(",atrim=0:{}", fnum(d)));
                }
                chain.push_str("[aout]");
                args.extend(["-filter_complex".into(), chain.clone(), "-map".into(), "[aout]".into()]);
                args.extend(audio_codec_args(ext));
                args.push(out.clone());
                media::ffmpeg(&args)?;
                Ok(Outcome::with_data(format!("mixed {} track(s): {out}", a.inputs.len()), json!({"path": out, "tracks": a.inputs.len(), "duration": a.duration})))
            },
        )?;

    registry
        .define::<DuckArgs>("audio.duck", "Duck a music bed under a voice-over (sidechain compression)")
        .description("Duck music under a spoken voice with ffmpeg's sidechaincompress, then mix the voice back on top: the music drops while the voice speaks and returns after. Tune threshold, ratio, attack and release. Like FilmCraft's ducked music bed. Costs nothing remote.")
        .group("audio")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Duck {} under {}", a.music, a.voice))),
            |ctx, a| {
                media::require_file(&a.music)?;
                media::require_file(&a.voice)?;
                let threshold = a.threshold.unwrap_or(0.05);
                let ratio = a.ratio.unwrap_or(8.0);
                let attack = a.attack.unwrap_or(20.0);
                let release = a.release.unwrap_or(300.0);
                let mv = a.music_volume.unwrap_or(1.0);
                if !(0.001..=1.0).contains(&threshold) {
                    return Err(TroupeError::invalid("threshold must be between 0.001 and 1"));
                }
                if !(1.0..=20.0).contains(&ratio) {
                    return Err(TroupeError::invalid("ratio must be between 1 and 20"));
                }
                if !(0.0..=5000.0).contains(&attack) || !(0.0..=9000.0).contains(&release) {
                    return Err(TroupeError::invalid("attack must be 0-5000 ms and release 0-9000 ms"));
                }
                if !(0.0..=4.0).contains(&mv) {
                    return Err(TroupeError::invalid("music_volume must be between 0 and 4"));
                }
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("duck_{}", uuid::Uuid::new_v4().simple()), "m4a"));
                let ext = audio_out_ext(&out).ok_or_else(|| TroupeError::invalid("output extension must be .wav, .mp3 or .m4a"))?;
                let chain = format!(
                    "[0:a]volume={mv}[bed];[1:a]asplit=2[sc][vo];[bed][sc]sidechaincompress=threshold={threshold}:ratio={ratio}:attack={attack}:release={release}:makeup=1[ducked];[ducked][vo]amix=inputs=2:duration=longest:normalize=0[aout]",
                    mv = fnum(mv), threshold = fnum(threshold), ratio = fnum(ratio), attack = fnum(attack), release = fnum(release),
                );
                let mut args: Vec<String> = vec!["-i".into(), a.music.clone(), "-i".into(), a.voice.clone(), "-filter_complex".into(), chain.clone(), "-map".into(), "[aout]".into()];
                args.extend(audio_codec_args(ext));
                args.push(out.clone());
                media::ffmpeg(&args)?;
                Ok(Outcome::with_data(format!("ducked music: {out}"), json!({"path": out, "threshold": threshold, "ratio": ratio, "attack_ms": attack, "release_ms": release})))
            },
        )?;

    registry
        .define::<TempoArgs>("audio.tempo", "Change an audio file's tempo without changing its pitch")
        .description("Speed up or slow down audio with ffmpeg's atempo (pitch preserved). Speed 0.25-4.0 (1.0 unchanged); values above 2 or below 0.5 are chained. Costs nothing remote.")
        .group("audio")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Tempo {}", a.input))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let speed = a.speed.unwrap_or(1.0);
                let chain = atempo_chain(speed).map_err(TroupeError::invalid)?;
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("tempo_{}", uuid::Uuid::new_v4().simple()), "m4a"));
                let ext = audio_out_ext(&out).ok_or_else(|| TroupeError::invalid("output extension must be .wav, .mp3 or .m4a"))?;
                let mut args: Vec<String> = vec!["-i".into(), a.input.clone(), "-af".into(), chain.clone()];
                args.extend(audio_codec_args(ext));
                args.push(out.clone());
                media::ffmpeg(&args)?;
                Ok(Outcome::with_data(format!("tempo {speed}x: {out}"), json!({"path": out, "speed": speed, "filter": chain})))
            },
        )?;

    registry
        .define::<SpeedArgs>("video.speed", "Speed up or slow down a video (optionally keeping its audio in sync)")
        .description("Retimes a video with setpts and, when audio is kept and pitch-preserving speed is wanted, atempo. Speed 0.25-4.0 (1.0 unchanged). Costs nothing remote.")
        .group("edit")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Retime {} to {}x", a.input, a.speed.unwrap_or(1.0)))),
            |ctx, a| {
                media::require_file(&a.input)?;
                let speed = a.speed.unwrap_or(1.0);
                let atempo = atempo_chain(speed).map_err(TroupeError::invalid)?;
                let has_audio = probe_audio_has_stream(&a.input);
                let keep_audio = a.keep_audio.unwrap_or(has_audio) && has_audio;
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("speed_{}", uuid::Uuid::new_v4().simple()), "mp4"));
                let mut args: Vec<String> = vec!["-i".into(), a.input.clone()];
                if keep_audio {
                    // atempo must be applied before setpts on audio; video and audio filters run independently.
                    let vf = format!("setpts=PTS/{:.6}", speed);
                    let af = atempo;
                    args.extend(["-filter_complex".into(), format!("[0:v]{vf}[v];[0:a]{af}[a]"), "-map".into(), "[v]".into(), "-map".into(), "[a]".into()]);
                    args.extend(["-c:v".into(), "libx264".into(), "-pix_fmt".into(), "yuv420p".into(), "-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]);
                } else {
                    let vf = format!("setpts=PTS/{:.6}", speed);
                    args.extend(["-vf".into(), vf.clone(), "-an".into(), "-c:v".into(), "libx264".into(), "-pix_fmt".into(), "yuv420p".into()]);
                }
                args.push(out.clone());
                media::ffmpeg(&args)?;
                Ok(Outcome::with_data(format!("retimed to {speed}x: {out}"), json!({"path": out, "speed": speed, "audio": keep_audio})))
            },
        )?;

    registry
        .define::<OverlayArgs>("video.overlay", "Overlay an image or logo on a video or image (watermark)")
        .description("Composite an overlay PNG/JPG on a base image or video with ffmpeg's overlay: position by number or expression (W/w/H/h), opacity 0-1, optional scale as a fraction of the base width. Like a watermark or logo layer. Costs nothing remote.")
        .group("image")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(
            |_, a| Ok(Plan::new(format!("Overlay {} on {}", a.overlay, a.input))),
            |ctx, a| {
                media::require_file(&a.input)?;
                media::require_file(&a.overlay)?;
                let opacity = a.opacity.unwrap_or(1.0);
                if !(0.0..=1.0).contains(&opacity) {
                    return Err(TroupeError::invalid("opacity must be between 0 and 1"));
                }
                let scale = a.scale;
                if let Some(s) = scale {
                    if !(0.01..=1.0).contains(&s) {
                        return Err(TroupeError::invalid("scale must be between 0.01 and 1"));
                    }
                }
                let x = a.x.clone().unwrap_or_else(|| "W-w-40".into());
                let y = a.y.clone().unwrap_or_else(|| "H-h-40".into());
                if [&x, &y].iter().any(|e| e.chars().any(|c| c == '\'' || c == ':' || c == ',' || c == ';')) {
                    return Err(TroupeError::invalid("x/y must be numbers or simple expressions (W, w, H, h, + - * /)"));
                }
                let mut ov = String::from("format=rgba");
                if let Some(s) = scale {
                    ov.push_str(&format!(",scale=iw*{}:-1", fnum(s)));
                }
                if (opacity - 1.0).abs() > 1e-9 {
                    ov.push_str(&format!(",colorchannelmixer=aa={}", fnum(opacity)));
                }
                let is_video = crate::caps::is_video_path(&a.input);
                let chain = format!("[1:v]{ov}[ov];[0:v][ov]overlay={x}:{y}");
                let default_ext = if is_video { "mp4" } else { "png" };
                let out = a.output.clone().unwrap_or_else(|| media::write_outputs(ctx, &format!("overlay_{}", uuid::Uuid::new_v4().simple()), default_ext));
                let mut args: Vec<String> = vec!["-i".into(), a.input.clone(), "-i".into(), a.overlay.clone(), "-filter_complex".into(), chain.clone()];
                if is_video {
                    args.extend(["-c:v".into(), "libx264".into(), "-pix_fmt".into(), "yuv420p".into(), "-c:a".into(), "copy".into()]);
                } else {
                    args.extend(["-frames:v".into(), "1".into()]);
                }
                args.push(out.clone());
                media::ffmpeg(&args)?;
                Ok(Outcome::with_data(format!("overlay composited: {out}"), json!({"path": out, "opacity": opacity, "x": x, "y": y})))
            },
        )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_presets_and_points_validate() {
        assert_eq!(curves_filter(Some("increase-contrast"), None, None, None, None).unwrap(), "curves=preset=increase_contrast");
        assert_eq!(curves_filter(None, Some("0/0 0.5/0.42 1/1"), None, None, None).unwrap(), "curves=master='0/0 0.5/0.42 1/1'");
        assert!(curves_filter(Some("bogus"), None, None, None, None).unwrap_err().contains("unknown curves preset"));
        assert!(curves_filter(None, Some("0.5/0.5 0.4/0.4"), None, None, None).is_err(), "non-increasing x");
        assert!(curves_filter(None, Some("0/0"), None, None, None).is_err(), "one point");
        assert!(curves_filter(None, None, None, None, None).is_err(), "nothing given");
        assert!(curves_filter(None, Some("0/0 1,1/1"), None, None, None).is_err(), "comma");
    }

    #[test]
    fn white_balance_ranges_are_enforced() {
        assert_eq!(white_balance_filter(Some(6500.0), None, None).unwrap(), "colortemperature=temperature=6500:mix=1:pl=1");
        assert!(white_balance_filter(Some(500.0), None, None).is_err());
        assert!(white_balance_filter(Some(40001.0), None, None).is_err());
        assert!(white_balance_filter(None, Some(0.5), None).unwrap().contains("colorbalance=gm=-0.25"));
        assert!(white_balance_filter(None, None, None).is_err());
        assert!(white_balance_filter(Some(6500.0), Some(2.0), None).is_err());
    }

    #[test]
    fn denoise_scales_with_strength() {
        assert_eq!(denoise_filter(None).unwrap(), "hqdn3d=2.4:3:1.8:2.1");
        assert!(denoise_filter(Some(0.1)).is_err());
        assert!(denoise_filter(Some(11.0)).is_err());
    }

    #[test]
    fn perspective_insets_are_bounded() {
        let f = perspective_filter(1000, 1000, 10.0, 10.0, 5.0, 6.0, None).unwrap();
        assert!(f.contains("x0=5:y0=10"), "{f}");
        assert!(f.contains("x1=993:y1=10"), "{f}");
        assert!(f.contains("x2=5:y2=989"), "{f}");
        assert!(f.contains("x3=993:y3=989"), "{f}");
        assert!(f.contains("interpolation=linear"), "{f}");
        assert!(perspective_filter(1000, 1000, 600.0, 0.0, 0.0, 0.0, None).is_err());
        assert!(perspective_filter(1000, 1000, 0.0, 0.0, 0.0, 0.0, Some("nearest")).is_err());
    }

    #[test]
    fn pixelate_and_channel_mixer_build_filters() {
        assert_eq!(pixelate_filter(None, None, None).unwrap(), "pixelize=width=16:height=16:mode=avg");
        assert_eq!(pixelate_filter(Some(8), Some(12), Some("max")).unwrap(), "pixelize=width=8:height=12:mode=max");
        assert!(pixelate_filter(Some(0), None, None).is_err());
        assert!(pixelate_filter(None, None, Some("median")).is_err());
        let f = channel_mixer_filter(&[1.0, 0.0, 0.0], &[0.0, 1.0, 0.0], &[0.0, 0.0, 1.0]).unwrap();
        assert_eq!(f, "colorchannelmixer=rr=1:rg=0:rb=0:gr=0:gg=1:gb=0:br=0:bg=0:bb=1");
        assert!(channel_mixer_filter(&[5.0, 0.0, 0.0], &[0.0, 1.0, 0.0], &[0.0, 0.0, 1.0]).is_err());
    }

    #[test]
    fn tempo_chains_beyond_the_single_range() {
        assert_eq!(atempo_chain(1.25).unwrap(), "atempo=1.25");
        assert_eq!(atempo_chain(4.0).unwrap(), "atempo=2,atempo=2");
        assert_eq!(atempo_chain(0.25).unwrap(), "atempo=0.5,atempo=0.5");
        assert!(atempo_chain(0.1).is_err());
        assert!(atempo_chain(10.0).is_err());
    }
}
