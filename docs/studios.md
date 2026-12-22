# Studios: Higgsfield-style features in troupe

For each studio this page records what troupe actually does today — the capabilities it calls,
the inputs, what happens, and an honest note on the primitive underneath. Where the Higgsfield
feature the studio is modelled on goes beyond the implemented primitive (masked inpainting,
trained likenesses, true upscalers, rotoscoping), the note says so.

## How the mapping works

troupe has no dedicated model for editing, face swapping, upscaling or style transfer. It has
one image path — `POST /api/v1/images` on OpenRouter with a prompt, optional `aspect_ratio`,
optional `resolution`, `n`, and any reference images as `input_references` — plus a video
submit/poll path, a speech endpoint and a chat completion endpoint. The creative tools are that
image path with a model-appropriate instruction and the source image attached:

| Capability | What it sends | Default model |
| --- | --- | --- |
| `image.edit` | the instruction as the prompt; the source image first, then any extra `references` | `google/gemini-nano-banana-3` |
| `image.remove_bg` | prompt "remove the background, transparent cutout"; the source image | `recraft/remove-background` |
| `image.upscale` | prompt "Upscale this image to {2K\|4K} resolution. Preserve … restore fine detail and sharpen textures. {prompt}"; the source image; `resolution` set | `google/gemini-nano-banana-3` |
| `image.angles` | one call per angle with "Show the same subject from a {angle} angle. Keep the identical identity … only the camera angle changes."; the source image | `google/gemini-nano-banana-3` |
| `image.face_swap` | fixed prompt: the first image is the target scene, replace its person's face with the face from the second image, keep pose, body, clothing, lighting and background | `google/gemini-nano-banana-3` |
| `image.effects` | "Apply this visual effect to the image: {effect}. Keep the subject recognisable. {instruction}"; the source image | `google/gemini-nano-banana-3` |
| `video.effects` | the prompt against a video model; an optional reference video URL as `input_references` | `bytedance/seedance-2.0` |
| `audio.generate` | the prompt through the speech endpoint with no voice | `bytedance-seed/seed-audio-1-5` |

Every one of them is `Remote`: it spends credits, so the dispatcher needs a human's approval
(or `-y` from a person at the CLI) and the spend and the saved image are recorded like any other
media call. Every image tool can override the model with `model`. Images are saved to
`<TROUPE_HOME>/outputs` and inserted into the `assets` table with the prompt, model and any
generation id.

## The studios

### UGC Reel

- **Capabilities.** `studio.reel`, then `render.reel`; the skills `ugc-reel` and `generate`.
- **Inputs.** `persona` (required), `product`, `brief`, optional `platform` (`tiktok`, `reels`,
  `shorts`; default `tiktok`), `seconds` (default 20), `mode` (`video`, the default, or
  `image`), `video_model`, `image_model`, `speech_model`, `text_model`, `voiceover` (default
  true). CLI: `troupe reel --persona … --product … --brief … [--platform] [--seconds] [--mode]
  [--video-model] [--text-model] [--no-voiceover]`.
- **What happens.** One `reel_…` run is created. (1) `media.text` writes strict JSON: a
  hook, three beats, a CTA and a five-point shot list, in the persona's tone. (2) The visual:
  in `video` mode `media.video` is submitted at 9:16, 1080p, no generated audio, the
  persona's references attached, duration `seconds` clamped to 4–15 (so the default 20 s
  reel submits a 15 s clip); in `image` mode `media.image` generates three 9:16 stills at 2K.
  (3) `media.speech` speaks the hook and the beats in the persona's voice (unless disabled).
  (4) a second `media.text` writes the caption and four hashtags. The run's state becomes
  `ready_for_review` and the caption is stored on the run. Publishing is a separate step.
- **Note.** The video visual is an asynchronous job: `studio.reel` returns its `job_id`, and
  you call `media.job` (`troupe call media.job job_id=…`) to poll it and download the clip
  into `outputs/`. `render.reel` uses the downloaded clip if one is attached to the run.
  `render.reel` itself is per clip: it scales and pads one clip (or the stills) and muxes one
  voiceover.

### Hook Formats

- **Capabilities.** `hooks.formats`, `hooks.fill`, `studio.hooks`; the skill `hook-variants`.
- **Inputs.** For `hooks.fill`: a `format` id and `values` keyed by slot name.
- **What happens.** `hooks.formats` returns the ten built-in templates with examples, a first
  visual beat and the observed reach benchmark. `hooks.fill` substitutes the slots and returns
  the line. `studio.hooks` (the Hook Multiplier) takes a persona, product and brief and either
  explicit `hooks` or a `count` (1–10, default 3) written by the text model, then runs a full
  `studio.reel` per hook (at most ten) and ranks the variants by a small heuristic score.
- **Note.** The score (0–1) rewards a question mark, a number, a strong opener (POV, "you", "I",
  "the") and a 6–14 word line; it is not a prediction of reach. Details and benchmarks:
  [`hooks.md`](hooks.md).

### AI Influencer

- **Capabilities.** `persona.set`, `persona.get`, `persona.list`, `persona.delete`;
  `studio.reel`, `studio.hooks`.
- **Inputs.** `id`, `name`, `handle`, `status` (`draft` or `active`), `identity`, `voice`,
  `brand_kit`, `meta`. `persona.set` merges: a field you leave out keeps its stored value.
- **What happens.** A persona is a row in the `personas` table. Its `brand_kit.tone` is used
  as the voice of the script, caption and hook prompts; its `voice.voice` is the default
  voice for `media.speech` when the persona is passed; its `identity.reference_images` are
  attached to every `media.image` and `media.video` call that names it. Deleting a persona is
  `Destructive` (approval) and leaves generated assets in place with the persona link cleared.
- **Note.** There is no form-driven character builder (tiers, traits, randomise) in this
  release. The skill `identity` walks an agent through creating a persona from reference
  photos; `persona.set` accepts any JSON you put in `meta`.

### Soul ID

- **Capabilities.** `persona.set` with `identity: {"reference_images": [url, …]}`; `media.image`,
  `media.video`, `studio.reel` with `persona`.
- **Inputs.** Reference image URLs the image or video model can fetch.
- **What happens.** The persona's references are appended to the call's `input_references`
  (images as `image_url` entries). With a persona attached, describe the scene, action and
  light, not the face.
- **Note.** This is reference-lock, not a trained model: troupe does not train anything, and
  identity can drift at extreme angles or styles. The skill suggests 5–20 clear photos. The
  research page's "same person, not pixel-identical" caveat applies.

### Face Swap

- **Capabilities.** `image.face_swap` (`target`, `face`, optional `model`).
- **Inputs.** `target` — the scene or body whose face is replaced; `face` — the source face.
- **What happens.** One image call with the fixed instruction above and `[target, face]` as
  the input references; the result is saved with the capability recorded on the asset.
- **Note.** It is an edit-model prompt, not a dedicated face-swap model or a pixel-locked
  swap. Angle mismatches, heavy lighting differences or something crossing the face can give
  unnatural results, and one face per call is the intent. Video face swap is not implemented
  (video effects can take a reference video, but there is no face-swap video capability).

### Upscale

- **Capabilities.** `image.upscale` (`image`, optional `resolution` `2K` or `4K` (default
  `2K`), optional `prompt`, optional `model`).
- **Inputs.** A source image URL.
- **What happens.** One image call to a strong edit model with the preservation prompt and
  `resolution` set to the tier; `prompt` adds what detail to restore.
- **Note.** This is prompt-driven re-rendering by a general image model, **not a dedicated
  upscaler**: fine detail may be invented, and small text or logos should be checked. There is
  no video upscale. The research page's advice — start from the best source, keep the prompt
  short, name what to preserve — applies.

### Edit Image

- **Capabilities.** `image.edit` (`image`, `instruction`, optional `model`, `aspect_ratio`,
  `resolution`, `references`).
- **Inputs.** The source image URL, a natural-language instruction, optional extra reference
  images for style or identity.
- **What happens.** One image call; the source goes first in `input_references`, the
  instruction is the prompt. Suits background changes, adding or removing objects, relighting
  and multi-reference composites.
- **Note.** There is no brush or mask argument: describe the region spatially. Layers and text
  editing are not implemented as such.

### Audio

- **Capabilities.** `media.speech` (`text`, optional `model`, `voice`, `instructions`,
  `format` `mp3`/`pcm`/`wav`, `persona`), `audio.generate` (`prompt`, optional `kind` `sfx` or
  `music`, `model`, `seconds`), and `video.effects` for video with a reference clip.
- **What happens.** `media.speech` calls OpenRouter's Text-to-Speech endpoint and saves
  `speech_<id>.<ext>`; the voice is `voice`, else the persona's `voice.voice`, else
  `speech_voice`. `audio.generate` calls the same endpoint with the default
  `bytedance-seed/seed-audio-1-5` model and no voice, saving `audio_<id>.mp3`.
- **Note.** `kind` and `seconds` are descriptive: the model is chosen by `model` and the
  prompt steers the result. There is no voice cloning, voice change, translation or lipsync.

### Angles

- **Capabilities.** `image.angles` (`image`, optional `angles`: a list of names, optional
  `model`).
- **Inputs.** One person or product reference image; the angles to generate. Defaults to
  `front view`, `three-quarter left`, `profile right`.
- **What happens.** One edit call per angle, each with the identity-preserving instruction and
  the source image; the spend estimate is per angle (about $0.06 each). The result lists
  `{angle, file}` for every saved image.
- **Note.** One edit call per angle — there is no 3D rotation control and no grid composition;
  check faces, hands and logos.

### Effects

- **Capabilities.** `image.effects` (`image`, `effect`, optional `instruction`, `model`);
  `video.effects` (`prompt`, optional `video`, `model`, `duration`).
- **Inputs.** An image and an effect name or description (e.g. "golden hour", "film grain",
  "anime", "claymation"), or a prompt for the video effect and optionally a reference video
  URL.
- **What happens.** `image.effects` is one edit call with the effect folded into the prompt.
  `video.effects` validates the duration against the model catalogue and submits an
  asynchronous video job (poll with `media.job`); with `video` set, the clip goes as a
  `video_url` input reference.
- **Note.** Both are prompt-driven; there is no library of preset effect templates or
  thumbnails in this release. Whether a reference video is honoured depends on the video model.

### Remove BG

- **Capabilities.** `image.remove_bg` (`image`, optional `model`).
- **What happens.** One image call to `recraft/remove-background` (override with `model`) with
  the cutout prompt; the result is saved as PNG.
- **Note.** It relies on the chosen model doing background removal. There is no background
  removal for video.

### Marketing

- **Capabilities.** `studio.reel`, `studio.hooks`, `render.reel`, `media.image`, `media.text`,
  `persona.set` (`brand_kit`), `social.status`, `studio.publish`; the skills
  `product-photoshoot`, `marketplace-cards`, `youtube-thumbnail`, `brandkit`. The character
  packs (`characters/<id>/character.json`, `cast.*`, `beat.*`) are a separate, newer layer for
  scripted creator clips — see [`mini-studio.md`](mini-studio.md).
- **What happens.** There is no template library. Marketing work is composed: a persona and
  brand kit (palette, tone) are stored with `persona.set`; `studio.reel` produces brief-led
  ads; `studio.hooks` tests openings; `media.image` with `references` produces product shots,
  hero banners, thumbnails and marketplace cards following a skill; `publish` posts after a
  human approves.
- **Note.** Templates, website-to-brand import and product catalogues are not implemented —
  the recipes live in the skills and in your prompts. The skills were derived from the
  research and from the `higgsfield-ai/skills` repository (see [`skills.md`](skills.md)).

### Ads Studio

- **Capabilities.** `media.text` (angles, headlines, copy), `media.image` (each concept),
  `persona.set` with a `brand_kit` (`palette`, `type`, `tone`, `logo`), `project.create`
  (`kind` `campaign`) to group the work; the skills `brandkit`, `product-photoshoot`,
  `marketplace-cards`.
- **What happens.** The ads flow is a composition, not a single capability: a text model
  returns N distinct angle concepts as JSON (angle, headline, body, CTA, visual direction),
  and each concept becomes an image call with the product references and a composition prompt
  in the brand's palette.
- **Note.** There is no quote-then-generate batch endpoint and no website scraper; the
  per-call approval plan and the budget cap are the cost gate. AI-rendered ad text must be
  checked, and invented testimonials or reviews must be labelled and truthful.

### Faceless

- **Capabilities.** `media.text` (script and caption), `media.speech` (narration),
  `media.image` / `media.video` (one visual per beat), `render.reel`; the skill
  `faceless-video`.
- **What happens.** The skill walks the flow: a text model writes a hook, beats and an outro
  as JSON at about 2.5 words per second; `media.speech` narrates it; one image per beat (9:16
  for Shorts/Reels, 16:9 for YouTube) or a clip for the opening; `render.reel` assembles the
  stills, the narration and the caption.
- **Note.** `render.reel` turns stills into a slideshow (about 2.5 s each, concatenated), not
  an animated one: the research page's zoom/pan idea is not implemented yet. For longer videos,
  generate beats as clips and assemble them separately. Sequence planning can also be done as a
  project: `project.create` with `kind` `ugc` and `series.plan` gives episodes, scenes and
  shots from a brief. `project.create` takes `title`, `kind` and `brief` (the CLI has no
  `--meta` flag; `project.update` / `troupe call project.create … meta=@meta.json` cover the
  rest).

### Mixed Media

- **Capabilities.** `video.effects` (`prompt`, optional `video`), `image.effects`.
- **Inputs.** A clip (URL) and a style prompt, or a still and a style.
- **What happens.** `video.effects` submits an effect job with the clip as a `video_url`
  reference if the chosen video model accepts one; `image.effects` restyles a still with an
  edit model.
- **Note.** Prompt-driven: there are no preset looks and no rotoscoping. If the goal is
  coherent motion, pick a model that supports reference video; otherwise restyle frames and
  label the result as experimental.

### Projects / Series

- **Capabilities.** `project.create` / `get` / `list` / `update` / `delete`, `episode.add` /
  `list`, `scene.add` / `list`, `shot.add`, `series.plan`, `episode.produce`,
  `series.produce`, `episode.render`; CLI `troupe project …` and `troupe series plan|produce|run`.
- **What happens.** A project is a production (campaign, series, microdrama); `series.plan`
  asks the text model for a JSON outline of episodes → scenes (setting, action, dialogue, a
  visual shot prompt) and stores it; production calls `media.video` (or `media.image` in
  `image` mode) per shot with the scene's cast persona and `media.speech` per dialogue line.
  `episode.render` then polls the submitted shot jobs, joins the shots in order into one
  vertical `.mp4` with `video.concat` and muxes the episode's dialogue voiceover.
- **Note.** Video shots are submitted as jobs and return a `job_id`; `episode.render` polls
  and downloads them (or call `media.job` yourself). `episode.produce` / `series.produce`
  do not call `episode.render` themselves: run `troupe call episode.render episode=<id>`
  after production. The dialogue audio is muxed as one track at the start, not aligned line
  by line. The full model and flow are in [`projects.md`](projects.md).

---

## What is not a studio here

- **Lipsync / talking heads from audio** — not implemented; the native video models may
  generate audio with a clip when `generate_audio` is set on `media.video`.
- **3D, layers, masks** — not implemented; the image tools are instruction-driven.
- **A template library, a marketplace or a community feed** — not implemented; the recipes are
  the skills and your prompts.
