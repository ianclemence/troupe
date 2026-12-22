---
name: edit-tools
description: >-
  Deterministic local finishing with ffmpeg and pure Rust: captions, grade presets, trim,
  concat, probe, speed, image adjust, crop, resize, transform, curves, white balance, denoise,
  pixelate, perspective, channel mixer, watermark, loudness, audio mix, ducking and tempo.
  No credits. Use when: "render", "concat", "trim", "caption", "grade", "crop", "denoise",
  "watermark", "loudness".
argument-hint: "[file] [operation]"
allowed-tools: troupe
---

# Edit tools

Every capability in this group is local and free.

## Video and audio

- `video.probe` reads streams and duration; `video.trim` cuts; `video.concat` joins
  clips or stills with an optional crossfade and narration; `video.grade` applies a
  look; `video.speed` changes rate.
- `captions.parse` reads a subtitle file, `captions.write` normalises and sorts cues,
  `captions.burn` burns them into the picture.
- `audio.loudness` normalises two-pass; `audio.mix` blends tracks; `audio.duck`
  lowers music under a voice; `audio.tempo` changes speed without pitch.

## Images

- `image.adjust`, `image.crop`, `image.resize`, `image.transform`, `image.curves`,
  `image.white_balance`, `image.denoise`, `image.pixelate`, `image.perspective`,
  `image.channel_mixer`.
- `video.overlay` composites a watermark, logo or picture over a clip.

## Rules

- Check the probe first and keep the source untouched (each tool writes a new file).
- Paths are argument vectors to ffmpeg, never a shell. A path with an apostrophe is
  fine for concat and unsafe for burned captions: rename it first.
