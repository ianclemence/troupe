---
name: ugc-reel
description: >-
  Produce a short-form UGC video for a persona (creator-style product review, try-on,
  unboxing or how-to). Writes a script with a hook, generates the visual and voiceover,
  writes a caption, and leaves the reel ready for a human to publish. Use when: "make a
  UGC video", "product review", "unboxing", "try-on", "creator-style ad", "vertical short
  for TikTok/Reels/Shorts".
argument-hint: "[persona] [product] [brief]"
allowed-tools: troupe
---

# UGC reel (troupe)

Turn a product brief into a vertical, creator-style short for one persona. The
persona is the recurring AI influencer: its identity references keep the same
face in every take, its voice speaks the script, and its brand kit sets the tone.

## Capabilities this skill uses

- `troupe_describe` for every capability before calling it: `persona.get`,
  `persona.set`, `studio.reel`, `studio.hooks`, `studio.publish`, `render.reel`.
- `persona.set` — create or update the persona when it is new.
- `studio.reel` — runs the whole pipeline and returns `script`, `visual`,
  `voiceover`, `caption` and a `run_id`.
- `render.reel` — turns the run's assets into one vertical `.mp4` (ffmpeg).
- `studio.publish` — human-only: record/post the finished reel.

## Workflow

1. **Confirm the persona.** `persona.get` with `id`. If missing, create it with
   `persona.set`: a `name`, `identity.reference_images` (5-20 clear face photos
   gives the most faithful identity, like a Soul ID), `voice` (`model`, `voice`),
   and a `brand_kit` (`tone`, `palette`).
2. **Pick the mode.** `video` (a generated clip) or `image` (three stills). For
   `video`, default to the configured `video_model` at 9:16 and 1080p; match the
   duration to the platform (5-15s) and the model's supported durations.
3. **Submit the reel.** `troupe_invoke` `studio.reel` with `persona`, `product`,
   `brief`, `platform`, `seconds`, `mode`. It returns the run id and every asset.
   This spends credits: it requires a human approval token. In `video` mode
   `studio.reel` polls the video job itself (up to `wait_seconds`, default 600)
   and only returns `ready_for_review` once the clip is downloaded; on timeout
   it leaves the run `video_pending` and names the `job_id` — poll it with
   `media.job` and then render.
4. **Render.** `render.reel` with the `run_id` assembles one vertical `.mp4`
   from the clip or stills, the voiceover and the caption burn-in.
5. **Hand off.** Show the caption and the render path. Publishing is a separate
   human decision: explain `studio.publish` needs a human approval.

## UX rules

- One question at a time; never dump JSON in chat.
- Speak the user's language; keep capability ids and flag names English.
- Do not promise a publish you cannot do: an agent cannot approve `studio.publish`.
- If the render is the only thing missing, say so and name the `render.reel` call.

## Composition tips

- The hook is the first 1-2 seconds: a question, a bold claim, or "POV:".
- Keep the script to ~2.5 words per second of runtime.
- Prefer natural light, handheld framing and a real location over a studio look.
- Disclose AI-generated content when the platform requires it (`ai_disclosed`).
