//! Assembly: build one MP4 from a clip's beats, using ffmpeg through argv
//! (never a shell). Each beat becomes a segment of exactly its span:
//!
//! - a still image gets a slow push-in (zoompan);
//! - a local video or a generated anchor clip is scaled/cropped and cut/looped
//!   to fill the span;
//! - a missing asset becomes a labelled placeholder card.
//!
//! The on-screen text of each beat is drawn from a text file (so any
//! character is safe), the segments are concatenated, a per-beat TTS voice is
//! delayed to the beat's start and mixed, loudness is normalised to the
//! character's target (default -14 LUFS), and an .srt is written beside the mp4.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::json;

use troupe_core::{Result, TroupeError};

/// What a beat segment is built from.
#[derive(Debug, Clone)]
pub enum Source {
    /// A still image; `zoom` is the end of the 1.0 -> zoom push-in.
    Still { image: String, zoom: f64 },
    /// A video to scale/crop (cut or looped to the span).
    Video { path: String },
    /// No asset was available: render a labelled placeholder card.
    Placeholder { label: String },
}

/// One beat ready to be assembled.
#[derive(Debug, Clone)]
pub struct Segment {
    pub index: usize,
    pub kind: String,
    pub t_start: f64,
    pub t_end: f64,
    pub on_screen: Option<String>,
    /// The spoken line for this beat (SRT fallback when no on-screen text).
    pub vo: Option<String>,
    pub source: Source,
    /// Voice-over file for this beat (already synthesised), if any.
    pub vo_file: Option<String>,
}

pub const FPS: u32 = 30;

pub fn ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn run_ffmpeg(args: &[String]) -> Result<String> {
    let output = Command::new("ffmpeg")
        .args(args)
        .output()
        .map_err(|e| TroupeError::provider(format!("cannot run ffmpeg: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect();
        return Err(TroupeError::provider(format!("ffmpeg failed: {}", tail.join(" | "))));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub fn fontfile() -> Option<String> {
    let candidates: &[&str] = if cfg!(windows) {
        &["C:/Windows/Fonts/segoeuib.ttf", "C:/Windows/Fonts/arialbd.ttf", "C:/Windows/Fonts/arial.ttf"]
    } else {
        &["/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf"]
    };
    candidates.iter().find(|p| Path::new(p).is_file()).map(|s| s.to_string())
}

fn filter_path(path: &str) -> String {
    path.replace('\\', "/").replace(':', "\\:").replace('\'', "\\\\'")
}

/// A drawtext filter that reads its text from a file, so no character of the
/// text needs escaping. `font_size` and the box position are in output pixels.
fn drawtext_file(textfile: &str, size: u32, y_expr: &str, w: u32) -> String {
    let font = match fontfile() {
        Some(p) => format!("fontfile='{}':", filter_path(&p)),
        None => String::new(),
    };
    format!(
        "drawtext={font}expansion=none:textfile='{}':fontcolor=white:fontsize={size}:x=(w-text_w)/2:y={y_expr}:shadowcolor=black:shadowx=2:shadowy=2:line_spacing=6:box=1:boxcolor=black@0.45:boxborderw={pad}",
        filter_path(textfile),
        pad = (w / 54).max(12),
    )
}

fn write_text(dir: &Path, name: &str, text: &str) -> Result<String> {
    let p = dir.join(name);
    std::fs::write(&p, text).map_err(|e| TroupeError::internal(format!("cannot write {}: {e}", p.display())))?;
    Ok(p.display().to_string())
}

/// Build one segment file. Returns its path. Every segment is exactly
/// `t_end - t_start` seconds of video-only h264, `w` x `h`, at `fps`.
pub fn build_segment(seg: &Segment, dir: &Path, w: u32, h: u32, fps: u32) -> Result<PathBuf> {
    let dur = (seg.t_end - seg.t_start).max(0.2);
    let frames = ((dur * fps as f64).round() as u32).max(1);
    let out = dir.join(format!("seg_{:02}_{}.mp4", seg.index, seg.kind));
    let out_s = out.display().to_string();
    let size = format!("{w}x{h}");
    let mut args: Vec<String> = vec!["-y".into(), "-hide_banner".into(), "-loglevel".into(), "error".into()];

    // The on-screen text, read from a file.
    let text_file = match seg.on_screen.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(text) => Some(write_text(dir, &format!("txt_{:02}.txt", seg.index), text)?),
        None => None,
    };
    let overlay_for = |vf: String, font_px: u32, y_expr: &str| -> String {
        match &text_file {
            Some(f) => format!("{vf},{}", drawtext_file(f, font_px, y_expr, w)),
            None => vf,
        }
    };

    match &seg.source {
        Source::Still { image, zoom } => {
            let zoom_end = if *zoom > 1.0 { *zoom } else { 1.0 };
            // Upscale first so the zoompan has room to move without jitter.
            let pre = format!("scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},scale={}:{}", w * 2, h * 2, w * 2, h * 2, w * 2, h * 2);
            let z = if zoom_end > 1.0 {
                format!("zoompan=z='1+{:.4}*on/{}':x='iw/2-(iw/zoom/2)':y='ih/2-(ih/zoom/2)':d={frames}:s={size}:fps={fps}", zoom_end - 1.0, frames.max(1))
            } else {
                format!("zoompan=z='1':d={frames}:s={size}:fps={fps}")
            };
            let vf = overlay_for(format!("{pre},{z},format=yuv420p"), (w / 20).max(34), "h*0.07");
            args.extend(["-i".into(), image.clone()]);
            args.extend(["-vf".into(), vf]);
            args.extend(["-frames:v".into(), frames.to_string()]);
        }
        Source::Video { path } => {
            let vf = overlay_for(
                format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},fps={fps},format=yuv420p"),
                (w / 20).max(34),
                "h*0.07",
            );
            args.extend(["-stream_loop".into(), "-1".into(), "-i".into(), path.clone()]);
            args.extend(["-vf".into(), vf]);
            args.extend(["-t".into(), format!("{:.3}", dur)]);
            args.extend(["-frames:v".into(), frames.to_string()]);
        }
        Source::Placeholder { label } => {
            let label_file = write_text(dir, &format!("label_{:02}.txt", seg.index), label)?;
            let vf = overlay_for(
                format!("scale={w}:{h},fps={fps},format=yuv420p,{}", drawtext_file(&label_file, (w / 30).max(24), "h*0.44", w)),
                (w / 20).max(34),
                "h*0.07",
            );
            args.extend(["-f".into(), "lavfi".into(), "-i".into(), format!("color=c=0x22201d:s={size}:r={fps}:d={dur:.3}")]);
            args.extend(["-vf".into(), vf]);
            args.extend(["-t".into(), format!("{:.3}", dur)]);
        }
    }
    args.extend(["-an".into(), "-c:v".into(), "libx264".into(), "-preset".into(), "veryfast".into(), "-pix_fmt".into(), "yuv420p".into(), "-r".into(), fps.to_string()]);
    args.push(out_s.clone());
    run_ffmpeg(&args)?;
    Ok(out)
}

/// Assemble the final clip from built segments (already on disk) and the
/// per-beat VO files. `vo_files`: (beat index, path, start seconds).
pub fn assemble(
    segments: &[Segment],
    seg_files: &[PathBuf],
    work_dir: &Path,
    out_mp4: &Path,
    w: u32,
    h: u32,
    total_dur: f64,
    vo_files: &[(usize, String, f64)],
    loudness_lufs: f64,
) -> Result<()> {
    if seg_files.is_empty() {
        return Err(TroupeError::invalid("no segments to assemble"));
    }
    // concat list
    let mut list = String::new();
    for f in seg_files {
        list.push_str(&format!("file '{}'\n", f.display().to_string().replace('\\', "/").replace('\'', "'\\''")));
    }
    let list_path = work_dir.join("concat.txt");
    std::fs::write(&list_path, list).map_err(|e| TroupeError::internal(e.to_string()))?;

    let mut args: Vec<String> = vec![
        "-y".into(), "-hide_banner".into(), "-loglevel".into(), "error".into(),
        "-f".into(), "concat".into(), "-safe".into(), "0".into(), "-i".into(), list_path.display().to_string(),
    ];
    // Voice inputs.
    let mut vo_inputs: Vec<(usize, String, f64, usize)> = Vec::new(); // (beat idx, file, start s, input index)
    let base_inputs = 1usize;
    for (i, (beat_idx, file, start)) in vo_files.iter().enumerate() {
        args.extend(["-i".into(), file.clone()]);
        vo_inputs.push((*beat_idx, file.clone(), *start, base_inputs + i));
    }
    let n = vo_inputs.len();
    let total_ms = (total_dur * 1000.0).round() as i64;
    let mut filter = String::new();
    if n == 0 {
        // Silent bed the length of the clip.
        args.extend(["-f".into(), "lavfi".into(), "-i".into(), format!("anullsrc=r=44100:cl=stereo")]);
        let idx = base_inputs;
        filter.push_str(&format!("[{idx}:a]atrim=0:{total_dur:.3},loudnorm=I={loudness_lufs}:TP=-1.5:LRA=11[aout]"));
        args.extend(["-filter_complex".into(), filter.clone()]);
        args.extend(["-map".into(), "0:v:0".into(), "-map".into(), "[aout]".into()]);
    } else {
        let mut mix_inputs = String::new();
        for (k, (_beat, _file, start, idx)) in vo_inputs.iter().enumerate() {
            let delay = ((start.max(0.0)) * 1000.0).round() as i64;
            filter.push_str(&format!(
                "[{idx}:a]aformat=sample_fmts=fltp:sample_rates=44100:channel_layouts=stereo,adelay={delay}|{delay}[a{k}];"
            ));
            mix_inputs.push_str(&format!("[a{k}]"));
        }
        filter.push_str(&format!(
            "{mix_inputs}amix=inputs={n}:duration=longest:normalize=0,apad=whole_dur={total_ms}ms,atrim=0:{total_ms}ms,loudnorm=I={loudness_lufs}:TP=-1.5:LRA=11[aout]"
        ));
        args.extend(["-filter_complex".into(), filter]);
        args.extend(["-map".into(), "0:v:0".into(), "-map".into(), "[aout]".into()]);
    }
    args.extend([
        "-c:v".into(), "copy".into(),
        "-c:a".into(), "aac".into(), "-b:a".into(), "192k".into(),
        "-t".into(), format!("{:.3}", total_dur),
        "-movflags".into(), "+faststart".into(),
        out_mp4.display().to_string(),
    ]);
    run_ffmpeg(&args)?;
    let _ = segments;
    let _ = w;
    let _ = h;
    Ok(())
}

/// Write an SRT from the beats' on-screen text (or the spoken line when no
/// on-screen text is set).
pub fn write_srt(segments: &[Segment], path: &Path) -> Result<()> {
    let mut out = String::new();
    let mut n = 0;
    for seg in segments {
        let text = seg
            .on_screen
            .clone()
            .filter(|t| !t.trim().is_empty())
            .or_else(|| seg.vo.clone().filter(|t| !t.trim().is_empty()))
            .or_else(|| segments.get(seg.index).and_then(|s| s.source_label().map(str::to_string)));
        let Some(text) = text else { continue };
        n += 1;
        out.push_str(&format!("{}\n{} --> {}\n{}\n\n", n, srt_time(seg.t_start), srt_time(seg.t_end), text));
    }
    std::fs::write(path, out).map_err(|e| TroupeError::internal(format!("cannot write {}: {e}", path.display())))?;
    Ok(())
}

impl Segment {
    fn source_label(&self) -> Option<&str> {
        match &self.source {
            Source::Placeholder { label } => Some(label),
            _ => None,
        }
    }
}

pub fn srt_time(secs: f64) -> String {
    let total_ms = (secs.max(0.0) * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let s = (total_ms / 1000) % 60;
    let m = (total_ms / 60000) % 60;
    let h = total_ms / 3600000;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

/// A probe helper: duration and video stream info via ffprobe (JSON).
pub fn probe(path: &Path) -> serde_json::Value {
    let output = Command::new("ffprobe")
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(path)
        .output();
    match output {
        Ok(o) if o.status.success() => serde_json::from_slice(&o.stdout).unwrap_or(json!({})),
        _ => json!({}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_times_are_formatted() {
        assert_eq!(srt_time(0.0), "00:00:00,000");
        assert_eq!(srt_time(4.5), "00:00:04,500");
        assert_eq!(srt_time(61.25), "00:01:01,250");
        assert_eq!(srt_time(3661.0), "01:01:01,000");
    }

    #[test]
    fn an_srt_lists_each_beat_with_text() {
        let dir = tempfile::tempdir().unwrap();
        let segs = vec![
            Segment { index: 0, kind: "talking_anchor".into(), t_start: 0.0, t_end: 4.0, on_screen: Some("People hate Happy Place. Hear me out.".into()), vo: None, source: Source::Placeholder { label: "x".into() }, vo_file: None },
            Segment { index: 1, kind: "still_push_in".into(), t_start: 4.0, t_end: 14.0, on_screen: None, vo: Some("spoken line".into()), source: Source::Placeholder { label: "label".into() }, vo_file: None },
        ];
        let p = dir.path().join("captions.srt");
        write_srt(&segs, &p).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("1\n00:00:00,000 --> 00:00:04,000\nPeople hate Happy Place. Hear me out.\n"));
        assert!(t.contains("2\n00:00:04,000 --> 00:00:14,000\nspoken line\n"), "{t}");
    }
}
