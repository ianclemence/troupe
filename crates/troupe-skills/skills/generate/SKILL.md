---
name: generate
description: >-
  Generate images, videos, speech and text with troupe's media capabilities over OpenRouter. Use when: "generate an image", "make a video", "animate this photo", "image-to-video", "write a script", "make a voiceover", "text-to-speech".
argument-hint: "[prompt] [--model <slug>]"
allowed-tools: troupe
---

# Generate (media)

troupe routes one prompt to OpenRouter's image, video, speech and text APIs.
Pick the model that fits the job and keep the request inside the model's own
advertised parameters.

## Capabilities

- `media.models` — list video models and their durations, resolutions, aspect
  ratios and input modalities. Call this before a video to pick valid parameters.
- `media.image` — generate images (`prompt`, `model`, `aspect_ratio`,
  `resolution`, `n`, `references`, `persona`).
- `media.video` — submit an asynchronous video job (`prompt`, `model`,
  `duration`, `resolution`, `aspect_ratio`, `generate_audio`, `frame_images`,
  `references`, `persona`); returns a `job_id`.
- `media.job` — poll the job and download the result into the outputs folder.
- `media.speech` — synthesize speech (`text`, `model`, `voice`, `instructions`,
  `format`, `persona`).
- `media.text` — write text (scripts, hooks, captions, copy).

## Model defaults

- **Image:** `bytedance-seed/seedream-4.5` (configured `image_model`).
- **Video:** `bytedance/seedance-2.0` (configured `video_model`). The catalog
  lists more: `google/veo-3.1`, `minimax/hailuo-3`, `alibaba/wan-3.0`,
  `kling/kling-3.0`, `x-ai/grok-imagine-video-1.5`, and more.
- **Speech:** `elevenlabs/eleven-v3` (configured `speech_model`).
- **Text:** the configured `text_model`.

## Workflow

1. **Discover.** `media.models` for video; `troupe_capabilities` with
   `group: "media"` for the rest.
2. **Validate.** Only pass a duration, resolution or aspect ratio the model
   lists. If unsure, omit it and let the provider default.
3. **Submit.** `media.image` / `media.video` / `media.speech` / `media.text`.
   Each spends credits and needs a human approval token: the first call returns
   `approval_required` with a plan and a token.
4. **Wait.** For video, call `media.job` with the `job_id` until it is
   `completed`; it downloads the clip and records the actual cost.

## Prompt craft

- Image/video prompts: present tense, concrete nouns, camera and light.
  "Slow push-in on a ceramic mug on a sunlit windowsill, morning light."
- Video: explicit camera verbs (`slow push-in`, `orbit`, `crane up`, `handheld`).
- Reference a persona instead of describing a face when identity matters.
- Keep image prompts under ~120 words; a long prompt dilutes signal.

## Pitfalls

- A `duration`/`resolution`/`aspect_ratio` the model does not support is a
  `400` from OpenRouter: check `media.models` first.
- A video job may be paid even if it fails later: do not blindly resubmit after
  a 5xx or a timeout.
- `media.image` returns signed URLs that expire; the images are saved to the
  outputs folder as soon as they arrive.
