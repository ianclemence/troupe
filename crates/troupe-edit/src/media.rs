//! Deterministic media operations on top of ffmpeg: colour grading presets,
//! image adjustments and transforms, probing, and edit-list assembly.
//!
//! Inspired by FilmCraft's grade presets and PhotoCraft's adjustment set: the
//! operations that should not cost a model call or a credit. Every ffmpeg call
//! is an argv array, never a shell, and writes into the troupe outputs folder.

use std::path::Path;
use std::process::Command;

use troupe_core::{Ctx, Result, TroupeError};

/// Run ffmpeg with the given argv prefix (`-y -hide_banner ...`).
pub fn ffmpeg(args: &[String]) -> Result<String> {
    let mut full: Vec<String> = vec!["-y".into(), "-hide_banner".into(), "-loglevel".into(), "error".into()];
    full.extend(args.iter().cloned());
    let out = Command::new("ffmpeg")
        .args(&full)
        .output()
        .map_err(|e| TroupeError::provider(format!("cannot run ffmpeg: {e}")))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(TroupeError::provider(format!("ffmpeg failed: {}", stderr.lines().rev().take(6).collect::<Vec<_>>().join(" | "))));
    }
    Ok(String::from_utf8_lossy(&out.stderr).to_string())
}

/// Run ffprobe and return its JSON (format + streams).
pub fn probe(path: &str) -> Result<serde_json::Value> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams", path])
        .output()
        .map_err(|e| TroupeError::provider(format!("cannot run ffprobe: {e}")))?;
    if !out.status.success() {
        return Err(TroupeError::provider(format!("ffprobe failed: {}", String::from_utf8_lossy(&out.stderr).lines().take(3).collect::<Vec<_>>().join(" | "))));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| TroupeError::provider(format!("ffprobe gave unreadable JSON: {e}")))
}

/// A colour-grade preset: an ffmpeg filter string applied to video/images.
pub fn grade_preset(name: &str) -> Option<&'static str> {
    match name.to_lowercase().replace('_', "-").as_str() {
        "warm" => Some("eq=saturation=1.12:gamma=1.02,colorbalance=rs=0.06:gs=0.02:bs=-0.06"),
        "cool" => Some("eq=saturation=1.05,colorbalance=rs=-0.05:gs=0.0:bs=0.08"),
        "cinematic" => Some("eq=contrast=1.12:saturation=0.95,colorbalance=rs=0.04:gs=-0.02:bs=0.06:rh=0.03:bh=-0.03,format=yuv420p"),
        "vintage" => Some("eq=contrast=0.92:saturation=0.8:brightness=0.03,colorbalance=rs=0.08:gs=0.03:bs=-0.05"),
        "teal-orange" => Some("eq=contrast=1.06:saturation=1.08,colorbalance=rs=0.08:gs=0.0:bs=-0.04:rh=0.06:gs=0.0:bh=0.1"),
        "bw" | "black-and-white" => Some("hue=s=0,eq=contrast=1.1"),
        "vivid" => Some("eq=contrast=1.08:saturation=1.35"),
        "noir" => Some("hue=s=0,eq=contrast=1.35:brightness=-0.05,vignette=PI/4"),
        "film-grain" => Some("noise=alls=12:allf=t,eq=contrast=1.05:saturation=0.95"),
        "vignette" => Some("vignette=PI/4.5"),
        "dreamy" => Some("gblur=sigma=1.2,eq=brightness=0.05:saturation=1.15:contrast=0.95"),
        _ => None,
    }
}

/// The list of preset names.
pub fn grade_preset_names() -> Vec<&'static str> {
    vec!["warm", "cool", "cinematic", "vintage", "teal-orange", "bw", "vivid", "noir", "film-grain", "vignette", "dreamy"]
}

/// The image-adjustment filter chain from numeric parameters.
#[allow(clippy::too_many_arguments)]
pub fn adjust_filter(
    brightness: Option<f64>,
    contrast: Option<f64>,
    saturation: Option<f64>,
    gamma: Option<f64>,
    hue: Option<f64>,
    sharpen: Option<f64>,
    blur: Option<f64>,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut eq: Vec<String> = Vec::new();
    if let Some(b) = brightness {
        eq.push(format!("brightness={:.3}", b.clamp(-1.0, 1.0)));
    }
    if let Some(c) = contrast {
        eq.push(format!("contrast={:.3}", c.max(0.0)));
    }
    if let Some(s) = saturation {
        eq.push(format!("saturation={:.3}", s.max(0.0)));
    }
    if let Some(g) = gamma {
        eq.push(format!("gamma={:.3}", g.clamp(0.05, 5.0)));
    }
    if !eq.is_empty() {
        parts.push(format!("eq={}", eq.join(":")));
    }
    if let Some(h) = hue {
        parts.push(format!("hue=h={h:.1}"));
    }
    if let Some(s) = sharpen {
        // unsharp amount ~ 0.5..3.0
        parts.push(format!("unsharp=5:5:{:.2}:5:5:0", s.clamp(0.1, 5.0)));
    }
    if let Some(b) = blur {
        parts.push(format!("gblur=sigma={:.2}", b.clamp(0.1, 40.0)));
    }
    if parts.is_empty() {
        parts.push("null".into());
    }
    parts.join(",")
}

/// The crop filter from either explicit pixels or a target aspect ratio
/// (center-crop) like `9:16`.
pub fn crop_filter(w: u32, h: u32, crop_w: Option<u32>, crop_h: Option<u32>, aspect: Option<&str>) -> Result<String> {
    if let (Some(cw), Some(ch)) = (crop_w, crop_h) {
        return Ok(format!("crop={cw}:{ch}:(iw-{cw})/2:(ih-{ch})/2"));
    }
    if let Some(ratio) = aspect {
        let parts: Vec<&str> = ratio.split(':').collect();
        if parts.len() == 2 {
            if let (Ok(rw), Ok(rh)) = (parts[0].trim().parse::<f64>(), parts[1].trim().parse::<f64>()) {
                if rw > 0.0 && rh > 0.0 {
                    // Center-crop to the target aspect: if the source is wider, crop width; else crop height.
                    return Ok(format!(
                        "crop='if(gt(iw/ih,{r}),ih*{r},iw)':'if(gt(iw/ih,{r}),ih,iw/{r})'",
                        r = rw / rh
                    ));
                }
            }
        }
        return Err(TroupeError::invalid(format!("aspect ratio `{ratio}` is not in W:H form")));
    }
    Ok(format!("crop={w}:{h}"))
}

/// The resize/pad filter: fit inside `w`x`h` keeping aspect, then optional pad.
pub fn resize_filter(w: u32, h: u32, pad: bool) -> String {
    if pad {
        format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1")
    } else {
        format!("scale={w}:{h}:force_original_aspect_ratio=decrease")
    }
}

/// A rotate/flip filter.
pub fn transform_filter(transform: &str) -> Result<String> {
    Ok(match transform {
        "rotate-90" | "rotate90" | "cw" => "transpose=1".into(),
        "rotate-180" | "rotate180" => "hflip,vflip".into(),
        "rotate-270" | "rotate270" | "ccw" => "transpose=2".into(),
        "flip-h" | "flip-horizontal" | "mirror" => "hflip".into(),
        "flip-v" | "flip-vertical" => "vflip".into(),
        other => return Err(TroupeError::invalid(format!("unknown transform `{other}`"))),
    })
}

/// Build a filter_complex for an edit list: N clips concatenated, optionally
/// with crossfade transitions between them of `transition_s` seconds.
/// Returns `(filter_complex, video_label, total_duration)`.
pub fn concat_filter(durations: &[f64], transition_s: f64) -> (String, String, f64) {
    let n = durations.len();
    if n == 0 {
        return (String::new(), "[vout]".into(), 0.0);
    }
    if n == 1 {
        return ("[0:v]null[vout]".into(), "[vout]".into(), durations[0]);
    }
    let has_xfade = transition_s > 0.0;
    if !has_xfade {
        let inputs: String = (0..n).map(|i| format!("[{i}:v]")).collect();
        return (format!("{inputs}concat=n={n}:v=1:a=0[vout]"), "[vout]".into(), durations.iter().sum());
    }
    // Chain xfade. xfade offset is the start time of the transition on the
    // combined stream: accumulated duration so far minus the transition.
    //
    // Invariant: a crossfade must be strictly shorter than the shortest clip.
    // ffmpeg tolerates a longer transition but then the duration arithmetic
    // (and the xfade offsets) are no longer what the caller is told, so clamp
    // it and report the effective value.
    let shortest = durations.iter().cloned().fold(f64::INFINITY, f64::min).max(0.01);
    let eff = transition_s.min(shortest * 0.9);
    let mut filter = String::new();
    let mut acc = durations[0];
    let mut prev = "0:v".to_string();
    for i in 1..n {
        let offset = (acc - eff).max(0.0);
        let out = if i == n - 1 { "vout".to_string() } else { format!("vx{i}") };
        filter.push_str(&format!("[{prev}][{i}:v]xfade=transition=fade:duration={eff}:offset={offset:.3}[{out}];"));
        prev = out;
        acc += durations[i] - eff;
    }
    filter.pop(); // remove trailing ;
    (filter, "[vout]".into(), acc)
}

/// Copy a text file wrote by a capability into the outputs folder.
pub fn write_outputs(ctx: &Ctx, name: &str, ext: &str) -> String {
    let safe: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).collect();
    ctx.paths.outputs().join(format!("{safe}.{ext}")).to_string_lossy().to_string()
}

/// Whether a path exists; a tiny helper for error messages.
pub fn require_file(path: &str) -> Result<()> {
    if Path::new(path).is_file() {
        Ok(())
    } else {
        Err(TroupeError::invalid(format!("no such file: {path}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grade_presets_are_known_names() {
        for name in grade_preset_names() {
            assert!(grade_preset(name).is_some(), "{name}");
        }
        assert!(grade_preset("definitely-not-a-preset").is_none());
        assert_eq!(grade_preset("Teal_Orange"), grade_preset("teal-orange"));
    }

    #[test]
    fn adjust_filter_builds_eq_and_more() {
        let f = adjust_filter(Some(0.1), Some(1.2), None, None, None, None, None);
        assert_eq!(f, "eq=brightness=0.100:contrast=1.200");
        let f2 = adjust_filter(None, None, None, None, Some(15.0), Some(1.0), Some(2.0));
        assert!(f2.contains("hue=h=15.0"));
        assert!(f2.contains("unsharp="));
        assert!(f2.contains("gblur="));
        assert_eq!(adjust_filter(None, None, None, None, None, None, None), "null");
    }

    #[test]
    fn crop_filter_handles_pixels_and_aspect() {
        assert_eq!(crop_filter(100, 100, Some(50), Some(40), None).unwrap(), "crop=50:40:(iw-50)/2:(ih-40)/2");
        assert!(crop_filter(100, 100, None, None, Some("9:16")).unwrap().contains("crop='if(gt(iw/ih,"));
        assert!(crop_filter(100, 100, None, None, Some("bogus")).is_err());
    }

    #[test]
    fn concat_filter_concatenates_and_xfades() {
        let (f, label, dur) = concat_filter(&[2.0, 3.0], 0.0);
        assert_eq!(f, "[0:v][1:v]concat=n=2:v=1:a=0[vout]");
        assert_eq!(label, "[vout]");
        assert!((dur - 5.0).abs() < 1e-9);

        let (f, _, dur) = concat_filter(&[2.0, 3.0, 4.0], 0.5);
        assert!(f.contains("xfade=transition=fade:duration=0.5:offset=1.500"));
        assert!(f.ends_with("[vout]"));
        // total = 2 + (3-0.5) + (4-0.5) = 8
        assert!((dur - 8.0).abs() < 1e-9);
    }

    #[test]
    fn transform_filter_maps_names() {
        assert_eq!(transform_filter("rotate-90").unwrap(), "transpose=1");
        assert_eq!(transform_filter("flip-h").unwrap(), "hflip");
        assert!(transform_filter("spin").is_err());
    }
}
