# Projects and series (microdramas)

A **project** is a long-running production: a campaign, a series, a microdrama. It holds the
structure of the work and nothing else — the media lives in the `assets` table and the
outputs folder. This page describes the model, the capabilities, the series pipeline and the
limits of the first release.

## The model

```
project  (proj_…)
 ├─ episode  (ep_…)   one deliverable: an episode of a series, or a single reel
 │   └─ scene  (sc_…)  a location/time/action unit with dialogue and a cast persona
 │       └─ shot  (sh_…)  one generated clip or still: a visual prompt and a duration
 └─ …
```

### Project

| Field | Meaning |
| --- | --- |
| `id` | `proj_` + 32 hex characters. |
| `title` | Required at creation. |
| `kind` | Free-form; `ugc` (default), `series`, `microdrama`, `campaign` or anything else. |
| `brief` | What the production is about. The series planner reads this. |
| `state` | `draft` → `planned` (set by `series.plan`); free-form via `project.update`. |
| `meta` | Free-form JSON (brand kit, platform, language, …). |
| `created_at`, `updated_at` | Timestamps. |

### Episode

| Field | Meaning |
| --- | --- |
| `id` | `ep_…`. |
| `project_id` | The owning project. |
| `seq` | Order within the project; the next number by default. |
| `title`, `brief` | The episode's title and what happens in it. |
| `state` | `draft` when added by hand, `planned` when written by `series.plan`, `producing` while `episode.produce` works on it, `produced` once the shots and dialogue exist, `rendered` when `episode.render` has joined every shot and muxed the dialogue. A partial render leaves it `produced` and names the unresolved jobs. |
| `run_id`, `meta` | `run_id` is the `eprun_…` run `episode.produce` created for this episode (null before producing); `episode.render` reads it to find the episode's dialogue audio. `meta` is free-form and not populated by the pipeline. |

### Scene

| Field | Meaning |
| --- | --- |
| `id` | `sc_…`. |
| `episode_id` | The owning episode. |
| `seq` | Order within the episode. |
| `title` | Optional. |
| `setting` | Where and when it takes place. |
| `action` | What happens. |
| `dialogue` | What is spoken; the producer turns this into voiceover. |
| `persona_id` | The cast persona, if any. Its identity references are attached to every shot in the scene. |
| `state` | `draft` or `planned`. |

### Shot

| Field | Meaning |
| --- | --- |
| `id` | `sh_…`. |
| `scene_id` | The owning scene. |
| `seq` | Order within the scene. |
| `prompt` | The visual prompt for this shot. |
| `duration` | Seconds, default 5. |
| `state` | `draft` → `submitted` (a video job) or `generated` (an image). |
| `job_id` | Set in video mode: the OpenRouter video job to poll with `media.job`. |
| `asset_path` | Set in image mode: the saved still. |

The tables are `projects`, `episodes`, `scenes` and `shots` in `state.db`; children are deleted
with their parent (`ON DELETE CASCADE`). `project.get` returns the whole tree — every episode,
its scenes and each scene's shots.

## Capabilities

| Capability | Tier | Inputs | Result |
| --- | --- | --- | --- |
| `project.create` | Write | `title`; optional `kind` (default `ugc`), `brief`, `meta` | The project document with its id. |
| `project.get` | Read | `id` | The project with `episodes` → `scenes` → `shots`. |
| `project.list` | Read | optional `limit` (default 50) | Projects, newest first. |
| `project.update` | Write | `id`; optional `title`, `state`, `brief`, `meta` | The updated project. |
| `project.delete` | Destructive (approval) | `id` | Deletes the project and its episodes, scenes and shots. Generated media files are kept. |
| `episode.add` | Write | `project`, `title`; optional `brief`, `seq` | The episode. |
| `episode.list` | Read | `project` | Episodes in order. |
| `scene.add` | Write | `episode`; optional `title`, `setting`, `action`, `dialogue`, `persona`, `seq` | The scene. |
| `scene.list` | Read | `scene` (takes an **episode** id) | The episode's scenes with their shots. |
| `shot.add` | Write | `scene`, `prompt`; optional `duration` (default 5), `seq` | The shot. |
| `series.plan` | Remote (approval) | `project`; optional `cast` (persona ids), `episodes` (1–20, default 1), `scenes` (1–10, default 3), `text_model` | Creates episodes, scenes and shots from the project brief. |
| `episode.produce` | Remote (approval) | `project`; optional `episode` (one episode id), `mode` (`video` default, or `image`), `shot_seconds`, `video_model`, `image_model`, `text_model`, `plan_first`, `episodes`, `cast` | Generates shots and dialogue voiceover for each episode (all episodes when `episode` is absent), records the episode's `run_id` and sets its state to `produced`. |
| `series.produce` | Remote (approval) | Same as `episode.produce` | Plans first when the project has no episodes (or `plan_first` is true), then produces every episode the same way as `episode.produce`. |
| `episode.render` | Exec (no approval, local ffmpeg) | `episode`; optional `transition_s` (default 0), `poll_jobs` (default `true`), `output` | Polls submitted shot jobs, joins the shots in order with `video.concat`, muxes the episode's dialogue voiceover, and returns the rendered `.mp4`. |

Adding to a missing parent is a clear `not_found` (`no project`, `no episode`, `no scene`).
The read and write capabilities are agent-safe; the three spending capabilities are refused
to an agent and return a plan and a token.

## The pipeline

### `series.plan`

1. Reads the project's `title` and `brief` and the names of any `cast` personas.
2. One `media.text` call (maximum 3,000 tokens, at the configured text model) asks for strict
   JSON: for each of `episodes` episodes, `scenes` scenes, each with `setting`, `action`,
   `dialogue` (one or two short spoken lines) and `shot` (a vivid visual prompt for a 5-second
   clip). The model's reply must parse as JSON or the call fails with the provider's text.
3. Persists the plan: new episodes with the next `seq` numbers and state `planned`; scenes
   with `persona_id` assigned round-robin from `cast`; one shot per scene, 5 seconds, state
   `planned`. The project's state becomes `planned`.
4. Returns the new episode ids and the next step.

The planner does not delete anything: calling it twice adds a second set of episodes. The plan
estimate is a text call (about $0.02).

### `episode.produce` (and `series.produce`)

For each target episode (the one named by `episode`, or every episode of the project):

1. A run is created (`eprun_…`, mode `series`), every spend is attributed to it, the episode's
   `run_id` is set to it and the episode's state becomes `produced`.
2. For each scene, for each shot, in order:
   - `mode = video` (the default): `media.video` with the shot's prompt, duration
     `shot_seconds` or the shot's own duration (clamped to 4–15), 1080p, 9:16, no generated
     audio, the cast persona attached. The shot records `job_id` and the state becomes
     `submitted`.
   - `mode = image`: `media.image` with the shot's prompt, 9:16, 2K, one image, the cast
     persona attached. The shot records `asset_path` and the state becomes `generated`.
3. If the scene has dialogue, `media.speech` speaks it (the persona's voice when there is a
   cast persona). Audio files are listed in the result as `dialogue_audio`.
4. The result lists, per episode: `run_id`, `mode`, `visuals` (per shot: its kind and either
   a `job_id` or `files`), `shot_files`, and `dialogue_audio`.

`series.produce` is `episode.produce` plus: if the project has no episodes yet (or `plan_first`
is true) it dispatches `series.plan` first with the `episodes` and `cast` it was given. It
produces every episode of the project.

### `episode.render` — assembling the episode into one `.mp4`

`episode.produce` submits video jobs and generates stills; **`episode.render`** finishes the
episode (`troupe-projects`, `Exec`, free):

1. For each scene and shot in order: if the shot is `submitted` with a `job_id`, it calls
   `media.job` to poll and download the clip (`asset_path` set, state `downloaded`); otherwise
   its existing `asset_path` (a still or a downloaded clip) is used.
2. The resulting files are passed, in order, to `video.concat` (`troupe-edit`) with
   `transition_s` (default 0 = hard cuts; clamped to shorter than the shortest clip) →
   one 1080×1920 `.mp4` in the outputs folder.
3. All dialogue audio recorded for this episode's run (the `run_id` `episode.produce` stored
   on the episode) is joined, in scene order, into one track and passed to `video.concat` as
   `audio`; when the episode has no dialogue audio the render is silent. The dialogue plays
   from the start of the episode, not aligned line by line to individual shots.
4. The episode becomes `rendered` only when every shot made it into the render. When a shot
   job is still running or a poll fails, the result keeps the episode `produced` and lists
   the unresolved job ids in `notes`.

```bash
troupe call episode.render episode=<episode-id> transition_s=0.4
# after the paid calls are approved and the video jobs are complete:
troupe call video.probe input=<the rendered mp4>
```

Full loop: `project.create` → `series.plan` → `episode.produce` (or `series.produce`) →
`episode.render`. `project.create` is a local write; `series.plan`, `episode.produce` and
`series.produce` spend and are approval-gated; `episode.render` is local ffmpeg and costs
nothing.

## Example CLI session

```bash
# create the project (a local write; no approval)
troupe --json project create "Glow Up" --kind series --brief "Two creators swap skincare routines and discover a serum that changes everything."

# plan: episodes -> scenes -> shots (a text call; it spends, so it needs approval)
troupe --plan series plan <project> --episodes 2 --scenes 3    # preview: a plan, no spend
troupe series plan <project> --episodes 2 --scenes 3          # refused with a token, e.g. apr_...
troupe approvals approve apr_...                              # a person approves the stored call
#  or decide inline as a person: troupe series plan <project> --episodes 2 --scenes 3 --yes

# inspect the structure
troupe project get <project>

# produce every episode: shots, dialogue voiceover, and assets
troupe series run <project> --yes

# or produce one episode only, with stills
troupe series produce <project> --episode <episode-id> --mode image --yes
```

From an agent (MCP): call the same capability ids with `troupe_invoke` and the same arguments
(`plan` → `episodes`, `scenes`, `cast`; `run` → `episodes`, `cast`). A gated call comes back
refused with the plan and a token for the human; it does not run until the human approves.

## What the pipeline guarantees

- **A plan before a spend.** `series.plan`, `episode.produce` and `series.produce` all carry
  estimates and produce a plan on `--plan` / `dry_run`; none is registered without one.
- **Approval at the gate.** They are `Remote`: an agent's call is refused and queued; a human
  approves the stored invocation. A person at the CLI uses the token or `-y`.
- **The budget cap holds.** Every estimate counts against the ledger before a handler runs
  and every spend is written to it; a call that would pass the cap is refused.
- **Everything is audited.** The planner and producer call `media.text`, `media.video`,
  `media.image` and `media.speech` through a registry as the pipeline actor, so each step is
  an audit row.
- **Identity.** A scene's cast persona is passed to each shot, so its references are attached.

## Limits of this release

Read these before spending on a long series:

- **Approval covers the dispatch, not every inner call.** Approving `series.produce` (or
  `episode.produce`) grants the pipeline's own nested media calls as it runs; the stated
  estimate counts the shots and dialogue of the project (about $0.25 per video shot, or $0.05
  per image shot, plus speech) and is rough, not a quote. The `production.plan` estimate is
  the same shape. Size the work with `--episodes` and `--scenes` first: each scene is one video
  submission (or one image) plus an optional speech call, and video models typically cost
  several cents per second of clip. The budget cap is the backstop.
- **Video shots are submitted, not downloaded.** In `video` mode `episode.produce` returns a
  `job_id` per shot and sets the shot's state to `submitted`; it does not poll.
  `episode.render` polls and downloads the clips (or you can call
  `troupe call media.job job_id=<job_id>` yourself; the clip lands in
  `<TROUPE_HOME>/outputs/<job_id>.mp4` and the actual cost is recorded on the ledger).
- **`episode.produce` does not render; `episode.render` does.** `series run` plans and
  produces (shots and voiceover) but does not call `episode.render`; run
  `troupe call episode.render episode=<episode-id>` after the video jobs complete. It is
  local ffmpeg and costs nothing.
- **Audio is per line, joined at render.** Each scene's dialogue is its own speech file;
  `episode.render` joins them in scene order and muxes the result from the start of the
  episode. Line-by-line synchronisation to shots is not there yet.
- **Planning is one model reply.** A malformed reply fails the call; calling `series.plan`
  again appends rather than replaces. There is no edit or reorder capability for scenes and
  shots — start a new project for a new plan.
- **Episode states follow the work.** `producing` while `episode.produce` runs, `produced`
  when shots and dialogue exist (even if a render was partial), `rendered` when
  `episode.render` has included every shot. Shots are put back in order by `seq` when rendering.
- **Preview the cost** with `--plan` on `series.plan`, `episode.produce` and `series.produce`;
  the plan's estimate is deliberately rough and the ledger is the record.
- **The web app** lists projects, creates them, shows one project's tree and its **What is
  next** line, and can plan, produce and render from the project dialog. **Automation** inside
  a project runs the same pipeline on a schedule (see [`automation.md`](automation.md)).
