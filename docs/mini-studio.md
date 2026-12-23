# The character-agnostic mini studio

troupe is Margo-agnostic. Margo is **character pack #1**; the engine, the
scripts and the provider router never name a creator. A new creator is a folder
plus a JSON file plus a reference pack, and the same `beat.generate` pipeline
renders their clips.

This page is the reference for the `cast` and `beats` capability groups.

## Three decoupled layers

| Layer | Where it lives | What it carries |
|---|---|---|
| Character pack (who + where) | `characters/<id>/character.json` + refs in `characters/<id>/refs/` | identity blocks, negative prompt, hero scene, face lock, angles, expressions, wardrobe looks, voice profile, scene camera/audio, generation defaults |
| Content pack (what is said) | `content/<character>/<clip>.json` | beats with timings, spoken line, on-screen text, beat type, expression, asset name, hook format, one promo feature and its window |
| Shared engine | `crates/troupe-packs` | `pack` (load/validate/seed), `identity`, `router`, `beatapi`, `assemble`, `qa`, `cost`, `render`, and the `caps` that expose it |

The engine only knows the interfaces: a `character_id`, a `look_id`, a
`promo_feature`, and beat types. Nothing in `crates/` names Margo except the
embedded seed files and the tests that exercise the shipped pack.

## Folder layout

At the troupe home (and mirrored in this repository's root as the shipped
packs):

```
characters/
  margo/character.json     + refs/ (12 stills: hero, face, 3 angles, 4 expressions, 3 looks)
  dev/character.json       + refs/   demo second character, same schema, zero code changes
  _template/character.json + refs/   copy this to onboard creator #3
content/
  margo/happy_place_01.json
  margo/normal_people_01.json
  dev/mystery_01.json
  _template.json
assets/
  books/                   book / cover b-roll cards
  products/                product UI loops (one per promo feature ui_asset)
config/
  providers.json           the generation router
  promo_features.json      the product layer (KindleBox features, swappable)
outputs/clips/<character>/<clip>/
  final.mp4  captions.srt  qa.json  cost.csv  cost.json  segments/...
data/cost_log.csv          per-clip ledger, appended by every beat.generate
```

`troupe` seeds the built-in packs into `TROUPE_HOME` on first run if they are
absent (never overwriting an existing file), and the packs root is `TROUPE_HOME`
(so the studio folder is `TROUPE_HOME/characters`, `.../content`, `.../config`,
`.../assets`). Set `TROUPE_PACKS_DIR` to use another studio folder instead,
for example the checkout root that holds `characters/`, `content/`, `assets/`
and `config/`.

The shipped references are **deliberately labelled placeholder stills**
(gradient cards such as "MARGO - hero scene reference - replace with a real
photo"), not photos of a real person. Replace the files in
`characters/margo/refs/` (same names) with real reference photos to get
identity-locked output. Product UI loops and book covers in `assets/` are
placeholders too; swap them for real cover art and screen recordings.

## `character.json`

The fields (see `characters/margo/character.json` for the full example):

- `id`, `display_name`, `niche`, `age_range`
- `voice_profile`: `provider`, `voice_id` (a provider voice id such as `af_bella`; leave it empty to use `speech_voice` from settings — a pack label like `margo_v1` is ignored and the settings voice is used), `pace`, `notes`, `instructions`
- `generation_defaults.tts_model` sets the speech model for this character; a model set for `tts` in `config/providers.json` wins over it
- `identity_blocks`: `face`, `accessories`, `texture`
- `negative_prompt`: sent to the image/video model as an explicit `Avoid: …` line in every generation prompt
- `references`: `hero_scene`, `face_lock`, `angles[]`, `expressions{name: path}`
- `looks{look_id}`: `image`, `prompt_fragment`, `use_for[]`
- `scene`: `hero`, `camera`, `audio`
- `generation_defaults`: `video_model`, `video_provider`, `image_model`,
  `image_provider`, `tts_model`, `duration_range[lo,hi]`, `aspect_ratio`,
  `resolution`, `loudness_lufs`, optionally `allow_claims`

All reference paths are relative to the character folder (`refs/...`).

## `script.json`

`id`, `character_id`, `look_id`, `hook_format`, `target_duration`,
`promo_feature`, `promo_window [start, end]`, `beats[]`.

A beat: `t_start`, `t_end`, `type` (`talking_anchor`, `still_push_in`,
`product_broll`, `b_roll`), `expression` (optional), `vo` (spoken line),
`on_screen` (overlay text), `asset` (optional asset name or id). Scripts name
the character, look and assets by id; they never contain image file paths for
the character.

Beat types:

- `talking_anchor`: the creator speaking to camera. The router sends this to
  BeatAPI Muse Video 2 in live mode; in preview the character's expression
  still (or look still) stands in.
- `still_push_in`: a book/cover still or a generated character still with a
  slow 1.0 -> 1.06 push-in. `<character>_still_<expression>` resolves to that
  expression's reference still (free); `book_broll_<slug>` resolves to
  `assets/books/<slug>.(png|jpg|mp4)`; otherwise an image is generated.
- `product_broll`: a local product UI loop, from the beat's `asset` or the
  script's promo feature `ui_asset`. Only inside the `promo_window` per QA.
- `b_roll`: any other local asset.

## Identity resolution (`cast.resolve`)

`cast.resolve { character, look, expression? }` returns:

- `positive`: the reference instruction, then `identity_blocks.face` +
  `accessories` + `look.prompt_fragment` + `scene.hero` + `scene.camera` +
  `identity_blocks.texture` in that order;
- `negative`: `character.negative_prompt`;
- `references`: `[hero_scene, face_lock, look.image]` in that order (max 3);
- `expression_ref`: the expression's ref when requested, else `null`.

The instruction is explicit: "Use ref 1 for face, hair, freckles, beauty mark
and setting. Use ref 3 for wardrobe only; ignore its studio background."
`hero_scene` is always first and `face_lock` second.

## The generation router (`config/providers.json`)

```json
{
  "talking_anchor": { "provider": "beatapi", "model": "", "cost_per_sec": 0.01, "max_sec": 30 },
  "still_push_in":  { "provider": "openrouter", "model": "", "cost_per_img": 0.03 },
  "product_broll":  { "provider": "local", "asset_dir": "assets/products" },
  "tts":            { "provider": "openrouter_tts", "model": "elevenlabs/eleven-v3", "cost_per_1k_chars": 0.015 }
}
```

Model selection: the config's `model` wins; otherwise the character's
`generation_defaults.<video|image>_model` when its `*_provider` matches the
routed provider; otherwise the studio default (`settings.video_model` /
`settings.image_model`). `beat.plan` shows each beat's render kind, provider,
model, seconds and the estimated cost without spending anything.

Config is read from the packs root (see "Folder layout": `TROUPE_HOME` by
default, or `TROUPE_PACKS_DIR` when set).

### BeatAPI Muse Video 2 (live anchors)

The adapter in `crates/troupe-packs/src/beatapi.rs` follows BeatAPI's public
contract (docs.beatapi.io, the official starter kit):

- `POST {base}/v1/videos/tasks` with `Authorization: Bearer $BEATAPI_API_KEY`:
  `{ model: "muse-video-2", prompt, duration: 4..30 whole seconds,
  aspect_ratio: "9:16", resolution: "720p", reference_images: [public https
  URLs] }`; response `data.id`.
- `GET {base}/v1/tasks/{id}`: status (`succeeded` / `failed` / ...),
  `output.url` or `output.media[0].url`.
- `POST {base}/v1/files` (multipart field `file`): local reference images are
  uploaded first because `reference_images` only accepts public https URLs;
  the returned `data.url` is used.
- Cost: $0.01 per second ($0.10 for 10s). Native audio is included by the
  model; the pipeline still muxes the character's TTS voice line.

Env: `BEATAPI_API_KEY` (required), `BEATAPI_BASE_URL` (default
`https://api.beatapi.io`). The bearer token is only sent to that origin.

If BeatAPI is not configured, set `talking_anchor.provider` to `openrouter` to
use troupe's OpenRouter video path (`media.video` / `media.job`) instead.

### Preview vs live

`beat.generate` has two modes:

- `mode=live`: calls providers according to the router (Muse Video 2 anchors,
  OpenRouter stills/TTS). It spends; the capability is `Remote` and a human
  must approve it (in the CLI approve the token or pass `--yes`; in the web app
  the normal approval modal appears). If a provider call fails, the beat falls
  back to the character's own still and the report says so.
- `mode=preview`: no provider calls at all. Local assets are used as they are,
  anchors and generated stills fall back to the character's own reference
  stills, and the voice track is silent. The result is a real assembled MP4,
  captions, QA and cost rows (all local, USD 0) so the timeline, overlays,
  promo beat and QA can be checked before spending. `beat.generate` still asks
  for approval in preview because the capability is `Remote`; in the CLI
  `troupe --yes beat render <script>` (or approving the token) runs it.

The default mode (when `mode` is omitted) is `live` when `OPENROUTER_API_KEY`
is set, else `preview`. A `BEATAPI_API_KEY` alone does not flip the default:
pass `--mode live` explicitly in that case. In `live` mode a failed anchor or
speech call does not fail the whole clip; the beat falls back and the result
carries `degraded: true` with per-beat notes and a `next_step`.

## Assembly (`assemble.rs`)

For each beat, a segment of exactly its span, 30 fps, `generation_defaults.resolution`
(1080x1920 by default), video-only h264:

- a still gets `zoompan` 1.0 -> 1.06 (slow push-in);
- a video (anchor clip, product loop) is scaled/cropped, looped if shorter than
  the beat and cut to the span;
- a missing asset becomes a labelled placeholder card.

The beat's `on_screen` text is drawn top-center, bold white with a dark box and
shadow, from a UTF-8 text file via `drawtext=expansion=none:textfile=...`, so
any caption character (percent, quotes, colons, apostrophes) is safe.
Segments are concatenated; the per-beat TTS files are delayed to their beat's
`t_start` with `adelay` and mixed with `amix`; the mix is normalised with
`loudnorm=I=<loudness_lufs>:TP=-1.5:LRA=11` (default -14 LUFS). `captions.srt`
is written from the on-screen text. Everything is ffmpeg through argv, never a
shell.

## QA (`qa.json`)

`beat.generate` writes a QA report with `ok` and a list of checks:

| check | rule |
|---|---|
| `duration_range` | assembled duration inside `generation_defaults.duration_range` |
| `target_duration` | within 1.5 s of the script's `target_duration` |
| `hook_first_3s` | opening beat starts at 0, lasts at least 1.5 s, has on-screen text, and its spoken and on-screen lines share at least half the content words |
| `promo_window` | at most one promo feature; it exists in `promo_features.json`; its `product_broll` beat(s) lie inside `promo_window`; the window starts 7-10 s before the end |
| `claims` | no claim/disclaimer wording from `qa::BANNED_PHRASES` unless the pack sets `allow_claims: true` |
| `identity_references` | every generated visual's log entry carried `hero_scene`, `face_lock` and the script's `look_id` (preview has no generated visuals and says so) |
| `collage_guard` | every reference handed to a provider came from the character's own folder or `assets/` |

`beat.generate` still returns the clip when QA fails (`qa.ok=false`,
`qa_failed` run state); the report names the checks to fix. A failed clip is
renamed to `qa_failed.mp4` and is not recorded as a video asset. Rendering the
same clip id again reuses the paid generation the previous run left on disk
(the `anchor_NN.mp4` / `still_NN*` visuals and `vo_NN*` voice files under the
clip folder, see `render::prior_render`) instead of calling the providers
again, so fixing a QA check does not cost the clip twice.

## Cost ledger

`data/cost_log.csv`, columns `clip_id,character_id,stage,provider,model,units,usd,retries,timestamp`.
Every beat appends its rows: visual (`video` / `image` / `local` / `placeholder`)
and `tts`; local rows are USD 0. Each clip also gets `cost.csv`, `cost.json`
(total and by stage). `troupe beat cost [--clip id]` reads the ledger back.
At the published BeatAPI rate and typical TTS prices, 10 clips of about 30 s
(anchor about 5 s each) sit in the roughly $2-4 range for anchors plus
fractions of a cent for speech; image stills add the OpenRouter image price.

## Promo features (`config/promo_features.json`)

`{ product, features{ id: { title, ui_asset, vo_template, on_screen, beats } } }`.
Scripts pick one feature by id (`promo_feature`); the product is not hardcoded
in the engine or the scripts. Shipped: `spoiler_position_lock`,
`nominate_vote`, `private_pace`, `manual_passages`, `calm_discussions`,
`overlap`, `private_highlights`. Swap products by editing this file.

## Capabilities

Group `cast` (10): `cast.list`, `cast.get`, `cast.resolve`, `cast.validate`,
`script.list`, `script.get`, `script.validate`, `promo.list`, `promo.get`,
`script.compose` (Remote: LLM writes a validated script).

Group `beats` (4): `beat.plan` (Read: per-beat routes + estimate),
`beat.generate` (Remote: the pipeline), `beat.clips` (Read: rendered clips),
`beat.cost` (Read: ledger).

## CLI

```
troupe pack list
troupe pack get margo
troupe pack resolve margo --look look1_knit --expression dead_serious
troupe pack validate
troupe pack scripts
troupe pack script margo_happy_place_01
troupe pack promo
troupe beat plan margo_happy_place_01
troupe --yes beat render margo_happy_place_01 --mode preview
troupe --yes beat render margo_happy_place_01 --mode live
troupe beat cost --clip margo_happy_place_01
troupe --yes beat compose --character margo --brief "..." --promo-feature spoiler_position_lock
```

The web app shows the packs as characters under **Characters** (next to the
Elements you create) and their scripts under **Scripts & clips**. The page
lists the scripts and the rendered clips (with the final MP4 playing in
place), and a **Render preview** button per script goes through the normal
approval flow.
`GET /api/characters`, `/api/characters/:id`, `/api/scripts`, `/api/scripts/:id`,
`/api/promos`, `/api/clips`, `/api/clip-cost` and nested
`/api/media/clips/<character>/<clip>/final.mp4` back the view.

## Onboarding creator #2 (or #3) with no code

1. `cp -r characters/_template characters/<id>` (PowerShell:
   `Copy-Item -Recurse characters\_template characters\<id>`) and edit
   `character.json`: identity blocks, negative prompt, looks, scene, voice,
   `generation_defaults`.
2. Put the reference stills in `characters/<id>/refs/` with the names the pack
   points at (`hero_scene`, `face_lock`, expression and look images).
3. `troupe pack validate --id <id>` — checks the schema and that every named
   file exists. Without `--id` it checks every pack; the `_template` and any id
   starting with `_` are reported as templates and do not fail the run.
4. Add `content/<id>/<clip>.json` (or `troupe beat compose`), then
   `troupe beat plan <clip>` and `troupe --yes beat render <clip> --mode preview`.

That is exactly how the shipped `characters/dev` demo was added: a folder, a
JSON file, four placeholder stills and one script. No code changed.
