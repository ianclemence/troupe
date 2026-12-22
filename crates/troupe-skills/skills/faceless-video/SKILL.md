---
name: faceless-video
description: >-
  Create a finished faceless explainer, documentary or story video - narration, visuals and captions with no presenter. Use when: "make a faceless video", "create a narrated explainer", "documentary short", "story video with no face".
argument-hint: "[topic] [duration] [language]"
allowed-tools: troupe
---

# Faceless video

A narrated short with no on-camera presenter: a script and voiceover, a
sequence of visuals, captions and an assembled vertical or landscape clip.

## Capabilities

- `media.text` — the script (hook, beats, outro) and the caption.
- `media.speech` — the narration (the persona's voice if one is given).
- `media.image` / `media.video` — one visual per beat (images are cheaper and
  faster; video for the opening beat).
- `render.reel` — assemble visuals + narration + captions into one `.mp4`.

## Workflow

1. **Script.** `media.text` with a prompt that asks for a hook, 3-6 beats and
   an outro, returned as strict JSON. Keep ~2.5 words per second.
2. **Narration.** `media.speech` the full script text.
3. **Visuals.** One image per beat (9:16 for Shorts/Reels, 16:9 for YouTube),
   consistent style across the set; or one generated clip for the hook.
4. **Render.** `render.reel` with the run id, or pass the asset paths.
5. **Review.** Check the pacing: no beat should sit longer than its line.

## Rules

- Style consistency matters more than any single image: reuse one style phrase
  across all beats.
- Captions: burn them in for muted autoplay platforms.
- `render.reel` turns stills into a slideshow at a fixed 2.5 s per still, with
  no zoom/pan. For motion, generate beats as clips with `media.video` and
  assemble those, or pass the clips directly to the render.
