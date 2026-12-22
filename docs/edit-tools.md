# Editing tools, and what was learned from FilmCraft and PhotoCraft

Two open-source pure-Rust editors were cloned and studied as reference
(`../troupe-ref/filmcraft`, `../troupe-ref/photocraft`, both MIT OR Apache-2.0):

- **FilmCraft** — a non-linear video editor: `engine`, `render`, `export`, `codecs`,
  `color`, `captions`, `project`, `edit`, `automation`, `scopes`, `audio-dsp`, `tts`,
  `text`, `ui-egui` (28 crates; hundreds of thousands of lines, and it depends on the
  git-only `storytold/craft-libs`).
- **PhotoCraft** — a clean-room Photoshop: `engine-core`, `algo`, `compose`,
  `engine-paint`, `engine-vector`, `ops` (undo/redo history over copy-on-write pixel
  tiles), `raster`, `text`, `color`, `doc` (24 crates).

They are far too large to port wholesale, and their crates are bound to their own
document/engine types (and to git dependencies that are unreachable offline). What
transfers is the **model of the work**, and a focused, troupe-native port of the parts a
UGC / microdrama pipeline needs every day.

## What was borrowed (ideas and models)

- **Captions as timed cues** (FilmCraft's `Caption` model: in/out ticks + text, cue ids
  and settings kept for round-trips, a forgiving SRT/VTT reader). Ported as a pure-Rust
  module with no dependencies.
- **Grade presets** (FilmCraft's `color` crate). Ported as a small table of ffmpeg filter
  chains.
- **An edit list** (FilmCraft's timeline: clips in order, transitions). Ported as a
  filter-graph builder for `concat` + `xfade`.
- **Deterministic pixel adjustments** (PhotoCraft's adjustment set: brightness, contrast,
  saturation, gamma, hue, sharpen, blur) and geometric transforms (crop to pixels or
  aspect, resize/pad, rotate, flip). Ported as ffmpeg-backed capabilities — the point is
  they cost no credits and no model call.
- **Undo/redo history and layers/masks/type/vectors/PSD** — deliberately not ported.
  troupe is a production pipeline; the model does generative edits, and the
  deterministic pass is for finishing touches.

## The new crate: `troupe-edit`

Modules: `captions` (pure Rust) and `media` (ffmpeg wrappers), registered as
capabilities:

| Capability | Group | Tier | What it does |
| --- | --- | --- | --- |
| `captions.parse` | captions | read | Parse SRT/VTT text or file into cues (`start`, `end`, `text`); forgiving on BOM/CRLF/comma/`.`. |
| `captions.write` | captions | write | Write cues (or a file) as `.srt` or `.vtt`. |
| `captions.burn` | captions | exec | Burn timed captions from SRT/VTT into a video (fit to the canvas first). |
| `video.grade` | edit | exec | Apply a colour preset (`warm`, `cool`, `cinematic`, `vintage`, `teal-orange`, `bw`, `vivid`, `noir`, `film-grain`, `vignette`, `dreamy`) to a video or image. |
| `video.trim` | edit | exec | Cut a video between start/end. |
| `video.concat` | edit | exec | Assemble clips/stills in order into one video; optional crossfade; optional narration mux; default canvas 1080×1920. |
| `video.probe` | media | read | ffprobe: format, duration, streams, resolution. |
| `image.adjust` | image | exec | brightness, contrast, saturation, gamma, hue, sharpen, blur. |
| `image.crop` | image | exec | centre-crop to pixels or to an aspect ratio (`9:16`, `1:1`, …). |
| `image.resize` | image | exec | scale to fit a target size, optional pad. |
| `image.transform` | image | exec | rotate 90/180/270, flip horizontal/vertical. |

## Verified live

- `captions.write` → SRT with two cues; `captions.burn` → a 1080×1920, 3.0 s mp4 with the
  captions rendered and audio kept.
- `video.grade preset=cinematic` → a 1080×1920 graded mp4; `video.probe` reports the
  dimensions.
- `video.concat` of two 3 s clips with a 0.5 s crossfade → **5.5 s** mp4, 1080×1920.
- `render.reel` (from `troupe-persona`) → h264 1080×1920 + aac.
- Unit tests cover timestamp parsing, SRT/VTT round-trip, cue normalisation, grade preset
  names, adjust/crop filter strings and the concat duration arithmetic
  (`cargo test -p troupe-edit`: 13 tests).

## Finishing tools (round two, ported from the same two editors)

A second pass added the finishing operations both editors users reach for. All are
deterministic ffmpeg calls (argv, no shell), cost nothing remote, and live in
`troupe-edit/src/enhance.rs`:

| Capability | Group | Tier | Source idea | What it does |
| --- | --- | --- | --- | --- |
| `image.curves` | image | exec | FilmCraft Curves / PhotoCraft Curves adjustment layer | tone curve: preset or master/red/green/blue point lists (`0/0 0.5/0.42 1/1`); works on images and video |
| `image.white_balance` | image | exec | FilmCraft temperature/tint, PhotoCraft white balance | Kelvin (1000-40000, 6500 neutral) and green-magenta tint (-1..1) |
| `image.denoise` | image | exec | PhotoCraft Reduce Noise | hqdn3d spatial+temporal noise reduction, strength 0.5-10 |
| `image.pixelate` | image | exec | PhotoCraft Pixelate | block mosaic, width/height 1-1024, avg/min/max |
| `image.perspective` | image | exec | PhotoCraft perspective crop / Free Transform | keystone correction by insetting top/bottom/left/right corners |
| `image.channel_mixer` | image | exec | PhotoCraft Channel Mixer | mix R/G/B outputs from R/G/B inputs (monochrome mixes included) |
| `video.overlay` | image | exec | PhotoCraft layer compositing | overlay a watermark/logo PNG/JPG with position, opacity and scale |
| `video.speed` | edit | exec | FilmCraft rate stretch | retime a clip 0.25-4x with `setpts` and, when audio is kept, pitch-preserving `atempo` |
| `audio.loudness` | audio | exec | FilmCraft loudness normalisation (BS.1770 / R128) | two-pass `loudnorm` to a target LUFS (default -14), true peak and LRA; reports the measured input loudness |
| `audio.mix` | audio | exec | FilmCraft audio mixer | mix two or more tracks with per-track volume and start delay |
| `audio.duck` | audio | exec | FilmCraft ducked music bed | sidechain-compress a music bed under a voice-over, then mix the voice back on top |
| `audio.tempo` | audio | exec | FilmCraft time stretch | speed up/slow down audio without changing pitch (atempo chain 0.25-4x) |

Verified live (debug build, real ffmpeg 9.1): all six image tools, the overlay, speed,
mix, tempo, duck and two-pass loudness ran on a real image/audio/video. For example
`audio.loudness input=voice.mp3 target_lufs=-14` measured `input_i=-22.35` and produced a
12.0 s m4a; `image.white_balance temperature=7200 tint=0.1` produced an image.
Unit tests cover the filter builders and their validation (`troupe-edit`: 19 tests).

Not ported, and why: the timeline/multi-track engine, GPU compositor, keyframes, layer
stacks and PSD round-trip, paint/brush engine, vector tools, font shaping, selections
and masks, and the effect-picker libraries are interactive-editor machinery; troupe is a
batch production pipeline whose generative work is model calls. The split the reference
editors reinforced: arithmetic finishing is deterministic and free; anything generative
is an OpenRouter call.

## Related: `episode.render`

`series.plan` turns a brief into episodes → scenes → shots; `episode.produce` generates
each shot (clip or still) and the dialogue voiceover; **`episode.render`** now finishes the
job: it polls submitted shot jobs to download their clips, then calls `video.concat`
(optional crossfade) to produce one vertical mp4 for the episode. That closes the
start-to-finish microdrama loop — plan → produce → render — with only the paid model
calls needing a human approval.

```bash
troupe project create "Glow Up" --kind microdrama --brief "A skincare drama in 3 episodes"
troupe series plan <project> --episodes 3 --scenes 3 --cast maya
troupe series produce <project> --yes          # shots + dialogue
troupe call episode.render episode=<episode_id> transition_s=0.4
```
