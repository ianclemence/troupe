//! render.reel: assemble one vertical .mp4 from a run's assets with ffmpeg.
//!
//! The reel pipeline leaves assets: a generated clip (or stills), a voiceover,
//! images and a caption. This capability turns them into a single clip:
//! - a video input is scaled/padded to 9:16 and muxed with the voiceover;
//! - still images become a slideshow with a gentle zoom, cross-faded;
//! - captions are burned in (drawtext) when a caption asset exists.
//!
//! ffmpeg is run through an argv array, never a shell, and the output is
//! always under the troupe outputs folder.

use serde::Deserialize;
use serde_json::{json, Value};
use schemars::JsonSchema;

use troupe_core::{Ctx, Effect, Outcome, Plan, Registry, Result, Tier, TroupeError};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RenderArgs {
    /// The reel run id (preferred): its assets are read from the store.
    pub run: Option<String>,
    /// Explicit video to use as the base (a local path).
    pub video: Option<String>,
    /// Explicit image paths for a slideshow base.
    pub images: Option<Vec<String>>,
    /// Explicit voiceover audio path.
    pub voiceover: Option<String>,
    /// Explicit caption text to burn in.
    pub caption: Option<String>,
    /// Output path; defaults to <outputs>/<run>.mp4.
    pub output: Option<String>,
    /// Width x Height; defaults to 1080x1920.
    pub resolution: Option<String>,
}

pub fn register(registry: &mut Registry) -> Result<()> {
    registry
        .define::<RenderArgs>("render.reel", "Assemble a reel into one .mp4")
        .description("Uses ffmpeg to turn a run's asset(s) into one vertical clip: video-or-stills + voiceover, captions burned in. Costs nothing remote; runs locally.")
        .group("render")
        .tier(Tier::Exec)
        .effect(Effect::Process)
        .agent_safe()
        .handlers(plan_render, apply_render)?;
    Ok(())
}

fn resolve_assets(ctx: &Ctx, a: &RenderArgs) -> Result<RenderInputs> {
    let mut video = a.video.clone();
    let mut images = a.images.clone().unwrap_or_default();
    let mut voiceover = a.voiceover.clone();
    let mut caption = a.caption.clone();
    if let Some(run) = &a.run {
        let assets = ctx.store.list_assets(None, 500)?;
        let mine: Vec<&Value> = assets
            .iter()
            .filter(|x| x.get("run_id").and_then(Value::as_str) == Some(run.as_str()))
            .collect();
        for asset in mine {
            let path = asset.get("path").and_then(Value::as_str).map(str::to_string);
            match asset.get("kind").and_then(Value::as_str).unwrap_or("") {
                "video" if video.is_none() => video = path,
                "image" => {
                    if let Some(p) = path {
                        images.push(p);
                    }
                }
                "audio" if voiceover.is_none() => voiceover = path,
                "caption" if caption.is_none() => caption = asset.get("prompt").and_then(Value::as_str).map(str::to_string),
                _ => {}
            }
        }
        // The studio stores the caption on the run meta as a convenience.
        if caption.is_none() {
            if let Some(run_row) = ctx.store.get_run(run)? {
                if let Some(c) = run_row.meta.get("caption").and_then(Value::as_str) {
                    caption = Some(c.to_string());
                }
            }
        }
    }
    Ok(RenderInputs { video, images, voiceover, caption })
}

struct RenderInputs {
    video: Option<String>,
    images: Vec<String>,
    voiceover: Option<String>,
    caption: Option<String>,
}

fn plan_render(ctx: &Ctx, a: &RenderArgs) -> Result<Plan> {
    if !ffmpeg_available() {
        return Err(TroupeError::unsupported(
            "ffmpeg was not found on PATH; install ffmpeg to render a reel",
        ));
    }
    let inputs = resolve_assets(ctx, a)?;
    let source = match (&inputs.video, inputs.images.len()) {
        (Some(_), _) => "video".to_string(),
        (None, n) if n > 0 => format!("{n} still(s)"),
        _ => return Err(TroupeError::invalid("nothing to render: give a run with assets, or a video/images")),
    };
    let est = if inputs.voiceover.is_some() { "with voiceover" } else { "silent" };
    Ok(Plan::new(format!("Render {source} {est} into one vertical .mp4"))
        .step("Scale/pad to 9:16 and cross-fade stills")
        .step("Mux the voiceover when present")
        .step("Burn in the caption when present")
        .data(json!({"has_voiceover": inputs.voiceover.is_some(), "has_caption": inputs.caption.is_some()})))
}

fn apply_render(ctx: &Ctx, a: &RenderArgs) -> Result<Outcome> {
    if !ffmpeg_available() {
        return Err(TroupeError::unsupported("ffmpeg was not found on PATH"));
    }
    let inputs = resolve_assets(ctx, a)?;
    let (w, h) = parse_resolution(a.resolution.as_deref().unwrap_or("1080x1920"));
    let output = a.output.clone().unwrap_or_else(|| {
        let name = a.run.clone().unwrap_or_else(|| format!("reel_{}", uuid::Uuid::new_v4().simple()));
        ctx.paths.outputs().join(format!("{name}.mp4")).to_string_lossy().to_string()
    });
    if let Some(parent) = std::path::Path::new(&output).parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    // The caption is written to a UTF-8 text file and drawn with
    // `drawtext=textfile=...`: caption text (percent signs, quotes, colons,
    // apostrophes, ...) then never has to be escaped inside an ffmpeg filter.
    let caption_file = match inputs.caption.as_deref().filter(|c| !c.trim().is_empty()) {
        Some(caption) => {
            let p = ctx.paths.outputs().join(format!("caption_{}.txt", uuid::Uuid::new_v4().simple()));
            std::fs::write(&p, caption)?;
            Some(p.to_string_lossy().to_string())
        }
        None => None,
    };
    let args = build_ffmpeg_args(&inputs, w, h, &output, caption_file.as_deref())?;
    let out = run_ffmpeg(&args)?;
    if let Some(p) = &caption_file {
        let _ = std::fs::remove_file(p);
    }

    // Record the rendered clip as an asset.
    let _ = ctx.store.insert_asset(&json!({
        "id": format!("rend_{}", uuid::Uuid::new_v4().simple()),
        "run_id": a.run,
        "kind": "render",
        "path": output,
        "meta": json!({"resolution": format!("{w}x{h}"), "with_voiceover": inputs.voiceover.is_some()}),
        "created_at": troupe_core::now(),
    }));
    if let Some(run) = &a.run {
        let _ = ctx.store.set_run_state(run, "rendered");
    }
    Ok(Outcome::with_data(format!("rendered {output}"), json!({
        "path": output,
        "resolution": format!("{w}x{h}"),
        "ffmpeg": out.lines().last().unwrap_or("done"),
    })))
}

fn ffmpeg_available() -> bool {
    std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn run_ffmpeg(args: &[String]) -> Result<String> {
    let output = std::process::Command::new("ffmpeg")
        .args(args)
        .output()
        .map_err(|e| TroupeError::provider(format!("cannot run ffmpeg: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(TroupeError::provider(format!("ffmpeg failed: {}", stderr.lines().rev().take(4).collect::<Vec<_>>().join(" | "))));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Ok(stderr.lines().rev().take(2).collect::<Vec<_>>().join(" | "))
}

fn parse_resolution(r: &str) -> (u32, u32) {
    let lower = r.to_lowercase();
    let parts: Vec<&str> = lower.split('x').collect();
    if parts.len() == 2 {
        if let (Ok(w), Ok(h)) = (parts[0].trim().parse(), parts[1].trim().parse()) {
            return (w, h);
        }
    }
    (1080, 1920)
}

/// Build the ffmpeg argv for a render. `-y` overwrites the output. When a
/// `caption_file` (a UTF-8 text file holding the caption) is given it is drawn
/// with drawtext's `textfile=` option.
fn build_ffmpeg_args(inputs: &RenderInputs, w: u32, h: u32, output: &str, caption_file: Option<&str>) -> Result<Vec<String>> {
    let mut args: Vec<String> = vec!["-y".into(), "-hide_banner".into()];
    // The caption text lives in `caption_file` (written by apply_render); the
    // drawtext filter points at it with textfile= so no caption character needs
    // filter escaping. The file exists only when the caption is non-empty.
    let caption = caption_file;
    let _ = &inputs.caption;

    match (&inputs.video, inputs.images.len()) {
        (Some(video), _) => {
            args.extend(["-i".to_string(), video.clone()]);
            if let Some(audio) = &inputs.voiceover {
                args.extend(["-i".to_string(), audio.clone()]);
            }
            let mut filter = format!(
                "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1"
            );
            if let Some(cap_file) = caption {
                filter.push_str(&drawtext(cap_file, w, h));
            }
            args.extend(["-vf".to_string(), filter]);
            if let Some(audio) = &inputs.voiceover {
                args.extend(["-map".to_string(), "0:v:0".to_string(), "-map".to_string(), "1:a:0".to_string()]);
                args.extend(["-shortest".to_string()]);
            }
            args.extend(["-c:v".to_string(), "libx264".to_string(), "-pix_fmt".to_string(), "yuv420p".to_string()]);
            if inputs.voiceover.is_some() {
                args.extend(["-c:a".to_string(), "aac".to_string()]);
            }
        }
        (None, n) if n > 0 => {
            // Slideshow from stills: each shown for 2.5s, no zoom by default.
            for img in &inputs.images {
                args.extend(["-loop".to_string(), "1".to_string(), "-t".to_string(), "2.5".to_string(), "-i".to_string(), img.clone()]);
            }
            if let Some(audio) = &inputs.voiceover {
                args.extend(["-i".to_string(), audio.clone()]);
            }
            let mut filter = String::new();
            for i in 0..n {
                if i > 0 {
                    filter.push(';');
                }
                filter.push_str(&format!(
                    "[{i}:v]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,format=yuv420p[v{i}]"
                ));
            }
            filter.push(';');
            let inputs_concat: Vec<String> = (0..n).map(|i| format!("[v{i}]")).collect();
            filter.push_str(&format!("{}concat=n={n}:v=1:a=0", inputs_concat.join("")));
            if let Some(cap_file) = caption {
                filter.push_str(&drawtext(cap_file, w, h));
            }
            filter.push_str("[vout]");
            args.extend(["-filter_complex".to_string(), filter]);
            args.extend(["-map".to_string(), "[vout]".to_string()]);
            if let Some(audio) = &inputs.voiceover {
                args.extend(["-map".to_string(), format!("{}:a:0", n), "-shortest".to_string()]);
            }
            args.extend(["-c:v".to_string(), "libx264".to_string(), "-pix_fmt".to_string(), "yuv420p".to_string()]);
            if inputs.voiceover.is_some() {
                args.extend(["-c:a".to_string(), "aac".to_string()]);
            }
            args.extend(["-t".to_string(), format!("{}", (n as f64) * 2.5)]);
        }
        _ => return Err(TroupeError::invalid("nothing to render")),
    }
    args.push(output.to_string());
    Ok(args)
}

fn drawtext(textfile: &str, w: u32, h: u32) -> String {
    // ffmpeg's drawtext needs a font. Windows has no fontconfig, so name a
    // system font explicitly; on Unix fontconfig resolves the family.
    let font = fontfile();
    let font_part = match &font {
        Some(path) => format!("fontfile='{}':", path.replace('\\', "/").replace(':', "\\:")),
        None => String::new(),
    };
    // The caption text is read from a file (textfile=): only the path needs
    // filter escaping, never the caption's own characters.
    let path_part = textfile.replace('\\', "/").replace(':', "\\:").replace('\'', "\\\\'");
    format!(
        ",drawtext={font_part}expansion=none:textfile='{path_part}':fontcolor=white:fontsize={size}:x=(w-text_w)/2:y=h*0.86:shadowcolor=black:shadowx=2:shadowy=2:line_spacing=6:box=1:boxcolor=black@0.35:boxborderw=16",
        size = (w / 22).max(28),
    )
}

/// A font file for drawtext, preferring a common system font that exists.
fn fontfile() -> Option<String> {
    let candidates: &[&str] = if cfg!(windows) {
        &[
            "C:/Windows/Fonts/segoeuib.ttf",
            "C:/Windows/Fonts/arialbd.ttf",
            "C:/Windows/Fonts/arial.ttf",
            "C:/Windows/Fonts/segoeui.ttf",
        ]
    } else if cfg!(target_os = "macos") {
        &["/System/Library/Fonts/Supplemental/Arial Bold.ttf", "/Library/Fonts/Arial.ttf", "/System/Library/Fonts/Helvetica.ttc"]
    } else {
        &["/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf"]
    };
    candidates.iter().find(|p| std::path::Path::new(p).is_file()).map(|s| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_parses_and_defaults() {
        assert_eq!(parse_resolution("1080x1920"), (1080, 1920));
        assert_eq!(parse_resolution("720x1280"), (720, 1280));
        assert_eq!(parse_resolution("nonsense"), (1080, 1920));
    }

    #[test]
    fn the_caption_is_drawn_from_a_textfile_not_inline() {
        // The caption text (any percent sign, quotes, colons, apostrophes) is
        // read from a file, so it is not part of the filter string at all; only
        // the file path is escaped (`:` -> `\:`).
        let d = drawtext("C:\\x\\caption.txt", 1080, 1920);
        assert!(d.contains("textfile='C\\:/x/caption.txt'"), "got {d}");
        assert!(!d.contains("text='"), "got {d}");
    }

    #[test]
    fn a_video_render_builds_a_scale_pad_mux_argv() {
        let inputs = RenderInputs {
            video: Some("clip.mp4".into()),
            images: vec![],
            voiceover: Some("voice.mp3".into()),
            caption: Some("Hello".into()),
        };
        let args = build_ffmpeg_args(&inputs, 1080, 1920, "out.mp4", Some("C:/tmp/caption.txt")).unwrap();
        let joined = args.join(" ");
        assert!(joined.contains("-i clip.mp4"));
        assert!(joined.contains("-i voice.mp3"));
        assert!(joined.contains("scale=1080:1920"));
        assert!(joined.contains("textfile='C\\:/tmp/caption.txt'"));
        assert!(joined.ends_with("out.mp4"));
    }

    #[test]
    fn a_slideshow_render_uses_loop_and_concat() {
        let inputs = RenderInputs {
            video: None,
            images: vec!["a.png".into(), "b.png".into()],
            voiceover: None,
            caption: None,
        };
        let args = build_ffmpeg_args(&inputs, 1080, 1920, "out.mp4", None).unwrap();
        let joined = args.join(" ");
        assert!(joined.contains("-loop 1"));
        assert!(joined.contains("concat=n=2"));
        assert!(!joined.contains("drawtext"));
    }
}
