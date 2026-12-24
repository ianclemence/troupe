# Architecture

troupe is one core and thin shells. The core owns every decision that matters — what may be
done, by whom, with what arguments, and what is recorded afterwards. The shells own
presentation only: the CLI, the loopback web app, the desktop window, the terminal dashboard
and the MCP server all assemble the same registry and call the same dispatcher.

```
   troupe (CLI)  ─┐
   troupe web    ─┤
   troupe-app    ─┤           troupe-core
   troupe tui    ─┤   capability registry + dispatcher
   troupe mcp    ─┘   permission tiers + approvals
                      spend ledger + audit trail + SQLite store
                                 │ the only path to a side effect
                 ┌───────────────▼──────────────────────────────────────┐
                 │  all capabilities, registered against the registry:  │
                 │  media · persona · projects · production · edit       │
                 │  packs · templates · skills · hooks · browser · mcp   │
                 │  provider · automation                                │
                 └───────────────┬──────────────────────────────────────┘
                                 │ HTTP, filesystem, processes
                 ┌───────────────▼──────────────────────────────────────┐
                 │  OpenRouter (text, image, video, speech) · outputs/  │
                 │  BeatAPI (Muse Video 2) · agent-browser + Chrome ·    │
                 │  ffmpeg · external MCP servers                        │
                 └──────────────────────────────────────────────────────┘
```

## Crates

| Crate | Role | Capabilities it registers |
| --- | --- | --- |
| `troupe-core` | Registry, dispatcher, tiers, approvals, budget, audit, SQLite store (including the project tables), settings, paths, HTTP client. | none (the core every other crate registers into) |
| `troupe-media` | The OpenRouter client (`openrouter.rs`), the model catalogue and video parameter checks (`models.rs`), the media capabilities (`caps.rs`), the creative tools (`creative.rs`), provider and model management (`provider.rs`). | `media.text`, `media.image`, `media.video`, `media.job`, `media.speech`, `media.models`; `image.models`, `audio.models`; `image.edit`, `image.remove_bg`, `image.upscale`, `image.angles`, `image.face_swap`, `image.effects`; `video.effects`; `audio.generate`; `provider.status`, `provider.configure`, `provider.test` |
| `troupe-packs` | The character-agnostic mini studio: character packs (`characters/<id>/character.json` + refs), beat scripts (`content/<character>/<clip>.json`), the identity resolver, the config-driven provider router, the BeatAPI Muse Video 2 adapter, ffmpeg beat assembly, QA, the per-clip cost ledger, prompt templates. | `cast.list` / `get` / `resolve` / `validate` / `sync`; `script.list` / `get` / `validate` / `compose`; `promo.list` / `get`; `beat.plan`, `beat.generate`, `beat.clips`, `beat.cost`; `template.list`, `template.get`, `template.add` |
| `troupe-persona` | Personas, the studio preset, hook variants, rendering with ffmpeg, social publishing. | `persona.set` / `get` / `list` / `delete`; `studio.reel`, `studio.hooks`, `studio.publish`; `render.reel`; `social.status` |
| `troupe-projects` | The production hierarchy, the series pipeline, the production team and automation. | `project.create` / `get` / `list` / `update` / `delete`, `episode.add` / `list`, `scene.add` / `list`, `shot.add`; `series.plan`, `episode.produce`, `episode.render`, `series.produce`; `production.team`, `production.prompt`, `production.plan`, `production.produce`; `automation.add` / `list` / `update` / `enable` / `remove` / `run_now` / `tick` |
| `troupe-edit` | Editing tools (inspired by FilmCraft and PhotoCraft): pure-Rust SRT/VTT captions; ffmpeg-backed grading, deterministic image adjustments and finishing (curves, white balance, denoise, pixelate, perspective, channel mixer, overlay), audio finishing (loudness, mix, duck, tempo), retime, edit-list assembly, probing, trimming. | `captions.parse`, `captions.write`, `captions.burn`; `video.grade`, `video.trim`, `video.concat`, `video.probe`, `video.speed`; `image.adjust`, `image.crop`, `image.resize`, `image.transform`, `image.curves`, `image.white_balance`, `image.denoise`, `image.pixelate`, `image.perspective`, `image.channel_mixer`, `video.overlay`; `audio.loudness`, `audio.mix`, `audio.duck`, `audio.tempo` |
| `troupe-skills` | Built-in and user skills; the built-in hook formats, user hook formats and hook recommendations. | `skills.list` / `get` / `search`; `hooks.formats`, `hooks.fill`, `hooks.add`, `hooks.remove`, `hooks.recommend` |
| `troupe-browser` | The `browser.*` wrapper around the `agent-browser` CLI. | `browser.open`, `navigate`, `back`, `forward`, `reload`, `snapshot`, `click`, `type`, `key`, `scroll`, `hover`, `screenshot`, `text`, `console`, `status`, `close`, `evaluate`, `viewport`, `tabs` |
| `troupe-mcp` | The MCP server (five tools) and the `mcp.*` client for external servers. | server: `troupe_groups`, `troupe_capabilities`, `troupe_describe`, `troupe_invoke`, `troupe_doctor`; client: `mcp.list`, `add`, `remove`, `enable`, `trust`, `test`, `call`, `call_trusted` |
| `troupe-server` | The loopback axum API and the bundled web app (`web/index.html`). | none — a view of the registry |
| `troupe-tui` | The ratatui dashboard: state, view, controller over a `Backend` trait. | none — a view of the registry |
| `troupe-app` | The native window: `tao` + `wry`, i.e. the platform web view (WebView2 on Windows). | none — it starts `troupe-server` in-process |
| `troupe-cli` | The `troupe` binary: the subcommands over the registry (`troupe --help` lists them). | none — it builds the one registry and calls it |

`troupe-cli/src/bootstrap.rs` is the composition root: `register_all` registers the capabilities
of media, persona, MCP, skills, browser, projects, edit and packs (the character-agnostic mini
studio: group `cast` and `beats`) against one `Registry` (129 capabilities in 22 domains). The
CLI uses it directly; the TUI and the desktop app get the same set; the MCP server wraps it.
`troupe-app` repeats the same eight registrations in its own `main.rs` because the bootstrap
lives in the CLI crate; keep the two lists in step when a crate is added.
Bootstrap also seeds the shipped character packs, scripts and config into the troupe home on
first run, never overwriting existing files.

## How everything is wired

Every surface — the web page, the desktop window, the terminal UI, the CLI,
and an agent over MCP — calls the same registry. The registry is the only
path to a side effect; storage and providers sit behind it.

```mermaid
flowchart TD
  WEB[Web app / desktop window] --> SRV[troupe-server]
  CLI[troupe CLI] --> REG
  MCP[Agent via MCP] --> REG
  SRV --> REG[Registry dispatch]
  REG -->|plan + approval gate| APP{Approved?}
  APP -->|no| Q[Queued token in store]
  APP -->|yes| CAP[Capability handler]
  CAP --> DB[(SQLite store)]
  CAP --> OR[OpenRouter]
  CAP --> BA[BeatAPI]
  CAP --> SOC[Social platforms]
  CAP --> FF[ffmpeg on this machine]
  SRV --> TICK[30s tick: automations + scheduled posts]
  TICK --> REG
```

## The capability

A capability is a struct, not a function pointer and not a document. The fields
that matter:

| Field | Purpose |
| --- | --- |
| `id` | Dotted, unique, stable: `media.image`, not `Generate`. |
| `group` | Discovery namespace: `media`, `image`, `video`, `audio`, `captions`, `edit`, `persona`, `studio`, `render`, `hooks`, `skills`, `social`, `browser`, `project`, `series`, `production`, `automation`, `templates`, `provider`, `mcp`, `cast`, `beats`. |
| `summary`, `description` | What a listing, `--help`, and an agent's tool description all read. |
| `tier` | `Read`, `Write`, `Exec`, `Destructive`, `Remote`. |
| `effect` | `Read`, `Write`, `Process`, `Data`, `Remote`. |
| `args_schema` | JSON Schema generated from the Rust argument struct, with `additionalProperties: false` so a misspelled argument is refused. |
| `supports_dry_run` | Whether a plan can be produced without touching anything. |
| `agent_safe` | Whether an agent may invoke it at all. |
| `human_only` | Reserved for a human, with or without an approval. |
| `idempotent` | Whether repeating the call is harmless. |
| `handler` | The implementation: one `plan` and one `apply` (typed handlers parse the arguments into the same Rust struct). |

Because the schema is generated from the same Rust struct the handler deserialises, the schema
cannot drift from the implementation.

## The dispatcher

`Registry::dispatch` is the only path to a side effect. It runs these checks in order and
refuses before the handler is reached:

1. **The operator declined.** `Approval::Denied` stops immediately; the attempt is still
   audited, because a refusal is a fact worth keeping.
2. **Human-only / agent-safe.** A `human_only` capability is refused to an agent regardless of
   any approval presented, and so is one that is not `agent_safe`. An approval is evidence a
   human agreed, not a token an agent may carry.
3. **The arguments.** Validated against the declared schema at the one boundary every caller
   crosses.
4. **The tier's approval requirement.** `Remote` and `Destructive` cannot run without an
   approval. Without one (and without a dry run) the dispatcher produces the plan and a
   single-use token, queues the invocation and refuses with `approval_required`; the token
   is carried on that error, so each surface returns the token for exactly the call it
   refused. A per-action threshold adds the gate to any other capability whose plan
   estimates at or above `approval_threshold_usd` (disabled while the threshold is `0`, the
   default; the shipped spending capabilities are already `Remote`, so the setting is for
   your own capabilities and estimates).
5. **Dry run.** A dry run returns the plan and changes nothing. A capability of an
   approval-gated tier must support it; the registry refuses to register one that does not.
6. **Idempotency** (after the gates above). A repeated call from the same actor with the
   same idempotency key and arguments returns the stored result instead of running again;
   the same key with different arguments is a conflict. The stored key is scoped to the
   actor, so one actor's replay can never answer another actor's call. The replay is
   audited like any other attempt. A capability that creates something or spends
   (`studio.reel`, `studio.publish`) declares `requires_idempotency_key`: a call without
   a key is refused before the budget check (a dry run still plans), so a retried request
   can only run once. The key travels as `--idempotency-key` on the CLI, `"key"` in the
   HTTP body or the `x-idempotency-key` header; the web app generates one per action and
   reuses it for a token-less approval.
7. **The budget.** If the ledger total has reached the cap, or the call's estimate would take
   it past the cap, the call is refused before the handler spends. `0` disables the cap.
8. **Run the handler**, then record the audit row for every attempt at a known capability,
   including refusals and idempotent replays, with arguments redacted for anything named like
   a key, secret, token or password. An unknown capability id is refused with `not_found`
   before the audit row exists, because the row records the capability's tier and effect.
   The audit row's `run_id` is the request's own (`--run` on the CLI, `run` in the HTTP body)
   or, failing that, the run the calling context belongs to.

The ordering is the design: human-only is checked before approval, so "approve it as an
agent" is not a thing that exists; decline is checked first, so a decline is final.

Who can present `Approval::Granted` is part of the surface contract: the MCP server never
does, and the web API dispatches with no approval so its token flow is the only way through.
The CLI takes `-y` / `--yes` as a person's explicit grant of a gated dispatch, and the desktop
window is the same HTTP API as the web app.

## Tiers

| Tier | Meaning | Approval |
| --- | --- | --- |
| `Read` | Inspection. Changes nothing. | No |
| `Write` | A local, reversible change (a persona row, a project, a hook format). | No |
| `Exec` | Starts a local job or polls it; runs local tooling (ffmpeg, the browser); runs due automations (`automation.tick`). | No |
| `Destructive` | Can lose data. | **Yes** |
| `Remote` | Spends money or acts on a remote service, or starts an external MCP server (`mcp.test`, `mcp.call`). | **Yes** |

Approval is required by the *tier*, not by the handler, so a new capability of the same risk
inherits the gate and a handler cannot forget to ask. `Read`, `Write` and `Exec` run without
approval for any actor the capability is open to; the practical gates are the spending and
remote tiers (`Remote`), deletion (`Destructive`) and the human-only flags.

Which capabilities sit where: the spending media and creative tools (`media.text`, `media.image`,
`media.video`, `media.speech`, `image.edit`, `image.remove_bg`, `image.upscale`, `image.angles`,
`image.face_swap`, `image.effects`, `video.effects`, `audio.generate`), `studio.reel`,
`studio.hooks`, `series.plan`, `episode.produce`, `series.produce`, `studio.publish`,
`script.compose`, `beat.generate`, `production.plan`, `production.produce`, `mcp.call` and
`mcp.test` are `Remote`. `persona.delete`, `project.delete` and `mcp.remove` are
`Destructive`. `human_only` is set on `studio.publish`, on `provider.configure` and on the MCP
client's configuration (`mcp.add`, `mcp.remove`, `mcp.enable`, `mcp.trust`). The deterministic image and
edit tools (`image.adjust`, `image.crop`, `image.resize`, `image.transform`, `video.grade`,
`video.trim`, `video.concat`, `video.probe`, `captions.*`) are `Exec` or `Write` and run locally
on ffmpeg at no cost.

## Approvals

An approval is a stored invocation:

1. A gated call is refused and a **plan** plus a single-use **token** is queued (`approvals`
   table) with the capability, arguments and actor.
2. A human runs `troupe approvals approve <token>` or clicks Approve in the web app or TUI.
   Approving first **claims** the token (one `UPDATE` guarded by `state = 'pending'`), so two
   concurrent approves cannot both run the side effect. It then replays the **stored**
   capability, arguments and actor with `Approval::Granted`. What was displayed and what
   executes cannot differ, because the executing arguments never come back from the client.
   A claimed token is consumed even if the replay then fails; the error is recorded on the token.
3. `troupe approvals deny <token>` dispatches with `Approval::Denied`, so the refusal reaches
   the audit trail.
4. A token is pending, granted or denied — once. An agent cannot approve or deny, even with a
   token its own call queued.
5. `mcp.call` on an `ask` server is `Remote`: the dispatcher queues the token, and the
   human-approved replay carries `approval_granted`, which the handler checks. `mcp.test` is
   `Remote` for the same reason: it starts the server process. A `deny` server refuses every
   actor on every path.

## Actors and surfaces

An `Actor` is who is asking: a human at a surface, or an agent naming its client.
A `Surface` is where they asked from: `cli`, `mcp`, `http`, `agent` or `daemon`. Both are
recorded on every audit row. The MCP server overrides the actor to an agent, so a caller cannot
claim to be a person. The web API dispatches `/api/invoke` and `/api/approve` as a person on
the HTTP surface (`human:http`); `GET /api/session` reports the page's actor label `human:web`
for display. The studio, series and packs pipelines act as `agent:studio`, `agent:series` and
`agent:packs` inside their own runs.

## Spend

Every generation writes a row to the `spend` table: the estimate from the plan and, when the
provider reports it, the actual cost, plus a status and the job id for video. The budget check
sums `COALESCE(actual_usd, estimated_usd)`. `troupe ledger` shows the total and the cap;
`settings.budget_cap_usd` (or `TROUPE_BUDGET_CAP_USD`) is the cap. The estimates are rough on
purpose; OpenRouter's reported cost and the ledger are the record. `output_dir` and
`use_ffmpeg` exist in the settings table but are not read: media always goes to
`TROUPE_HOME/outputs` and rendering always runs ffmpeg when `render.reel` is called.
Reference images can be public `https://` links, data URLs, local file paths or `/api/media/...`
paths; `resolve_reference` (`troupe-media/src/caps.rs`) turns local paths into base64 data URLs
before the provider call. BeatAPI anchor spend is written to the same ledger, and a completed
video job with no download URL is an error, not a silent success.

## Runs

A reel is a `run`: a goal, a mode, a state (`active` → `ready_for_review` → `rendered` →
`published`), a cost, and a sequence of audited capability calls. The studio threads the run
id through every inner call; a series production creates an `eprun_…` run per episode. Assets
carry the run id, which is what `render.reel` reads to find a run's clip or stills, voiceover
and caption. `beat.generate` creates a `clip_<character>_<short>` run per clip and sets the
run state to `rendered` (QA passed) or `qa_failed`; its clip files live under
`TROUPE_HOME/outputs/clips/<character>/<clip>/` and its cost rows in `TROUPE_HOME/data/cost_log.csv`.

The mini studio (`troupe-packs`) is the second pipeline that calls other capabilities through
a registry: `beat.generate` dispatches `media.video` / `media.job`, `media.image` and
`media.speech` as a pipeline actor with the approval granted by its own gated call, exactly
as `studio.reel` does. In `mode=preview` it makes no provider calls at all; `config/providers.json`
routes `talking_anchor` to BeatAPI Muse Video 2 by default. See [`mini-studio.md`](mini-studio.md).

## Why the studio calls the registry, not the clients

`studio.reel`, `studio.hooks` and the series pipeline call `media.text`, `media.video`,
`media.image` and `media.speech` **through a registry** and its dispatcher as a pipeline
actor, with the approval granted by the gated outer call. The pipeline is therefore audited
step by step, and a change to a tier or a signature propagates to it with no separate code to
update.

## State

SQLite at `TROUPE_HOME/state.db` (default: the platform data directory, or `TROUPE_HOME` when
set), with a versioned schema (v4, `SCHEMA_VERSION` in `store.rs`) migrated on open. Tables:
`audit`, `runs`, `spend`, `approvals`, `personas`, `assets`, `mcp_servers`, `idempotency`,
`settings`, `projects`, `episodes`, `scenes`, `shots`, `automations`. Generated media, downloads, renders and
browser screenshots go to `TROUPE_HOME/outputs`; the mini studio reads its packs from
`TROUPE_HOME/characters`, `content`, `assets` and `config` (seeded on first run) and writes
its ledger to `TROUPE_HOME/data/cost_log.csv`. Settings are layered: defaults,
`TROUPE_HOME/settings.toml`, then the environment.

## The web server security model

`troupe web` serves the web app on all interfaces (`0.0.0.0`, default port 4317, `--port 0`
asks the OS for one), like Kaya's web console, so a phone on the same network or tailnet can
open it. The host allow-list accepts `127.0.0.1`, `localhost`, `[::1]` or any literal IP
address on the bound port; a DNS name is refused. The bearer token, the origin check against
the same host and the absence of CORS still apply to every request. `troupe web --no-lan`
limits the server to loopback.

1. **A bearer token on every `/api/*` call.** 256 bits, hex-encoded, from the OS random source
   (32 bytes from `/dev/urandom`, or two UUIDs on Windows), compared in constant time. The
   server injects the token into the page it serves, so the page presents it on its own
   same-origin requests. `troupe web` (and `--print`) prints the plain URL, `http://127.0.0.1:<port>/`; the token exists only in the page the server serves, never in the URL.
2. **All interfaces by default.** The server binds `0.0.0.0` and accepts a literal IP in the Host header for this device's network; a DNS name is refused. `--no-lan` binds `127.0.0.1` only.
3. **A host allow-list.** A `Host` header other than `127.0.0.1:PORT`, `localhost:PORT` or
   `[::1]:PORT` is refused with `403`.
4. **An origin check, and no CORS.** An `Origin` is accepted only when it is exactly one of the
   allowed origins: `http://127.0.0.1`, `http://localhost`, `http://[::1]`, each with or without
   the server's port (`:PORT`). Any other `Origin`, including a look-alike such as
   `http://127.0.0.1.evil.com`, is refused with `403`. A request with no `Origin` (a direct
   raw client that already holds the token) is accepted; a missing or empty `Host` is refused
   with `403`. `OPTIONS` is never answered (`405`) and no CORS headers are sent, so another
   site's script cannot call the API.

A browser cannot claim to be an approval: a gated call over `/api/invoke` returns the plan
and a token, and `/api/approve` replays the server's stored record of the invocation, never
arguments from the client. The API is a view of the registry: `GET /api/capabilities` is
`Registry::search`, `POST /api/invoke` is `Registry::dispatch`, and several read endpoints
(`/api/hooks`, `/api/projects`, `/api/social`, `/api/models`, `/api/skills`) dispatch the read
capability instead of querying the store themselves.

The routes:

| Route | Contents |
| --- | --- |
| `GET /` | The web app with the token injected. |
| `GET /api/session` | Version, port, home, groups, pending approval count, actor (`human:web`). |
| `GET /api/capabilities`, `/api/capabilities/:id`, `/api/groups` | The catalogue and one capability's schema and flags. |
| `POST /api/invoke` | `{id, args, dry_run, run, key}` → `Registry::dispatch` as `human:http`; a gated call returns the token. |
| `POST /api/approve`, `POST /api/deny` | `{token}` → replay or decline the stored invocation. |
| `GET /api/approvals` | Pending and decided tokens. |
| `GET /api/personas`, `/api/assets`, `/api/skills`, `/api/runs`, `/api/ledger`, `/api/audit` | The store's lists and the ledger. |
| `GET /api/hooks`, `/api/projects`, `/api/projects/:id`, `/api/social`, `/api/models`, `/api/stats` | Hook formats; projects and one project's tree; publishing status; the model catalogue; counts by asset kind. |
| `GET /api/characters`, `/api/characters/:id`, `/api/scripts`, `/api/scripts/:id`, `/api/promos`, `/api/clips`, `/api/clip-cost` | The mini studio's read views: character packs, clip scripts, promo features, rendered clips, the per-clip cost ledger. `?character=<id>` filters scripts and clips. |
| `GET /api/media/*path` | A file from the outputs folder, by sanitised path segments: flat files and nested clip paths such as `clips/margo/margo_happy_place_01/final.mp4`. Segments are `[A-Za-z0-9._-]` only, empty, `.` and `..` segments are refused, and the resolved file must stay inside `outputs/`. A `GET` on this route (or `/api/character-media/*`) may carry the token as `?token=` instead of the `Authorization` header, because `<img>` and `<video>` cannot send a header; no other route accepts a query token. |
| `GET /api/character-media/*path` | A character reference photo from `characters/`, same segment rules. |
| `POST /api/upload` | Save an attached file (data URL in the body) under `outputs/uploads/` and record it as an asset; returns its media path and data URL. Body limit 48 MB. |
| `GET /api/library`, `POST /api/library/tag`, `POST /api/library/delete` | The Assets library: list uploaded and generated media, set name and tags, remove an asset (an uploaded file is deleted from disk). |
| `GET /api/automations?project=` | The project's automations. |
| `GET /guide` | The written guide (`docs/guide.md`) rendered as a page. No token. |

The desktop app (`troupe-app`) starts the same router in-process on an OS-chosen loopback port
and loads the URL in a `tao` window with a `wry` web view — WebView2 on Windows, so WebView2
has to be installed. It registers the same set of capabilities as the CLI's `bootstrap.rs`
(media, persona, MCP, skills, browser, projects, edit and packs), serves the same bundled page
at the same routes, and seeds the shipped packs the same way; it holds no rules of its own.
Any change to the web app reaches the desktop window with no second edit. `troupe app` launches the `troupe-app` binary that
sits beside `troupe`. The window carries the app icon, a minimum size (960x620), and remembers its size, position and page
zoom in `window-state.json` under the troupe home. Only one desktop window runs at a time: the process holds a loopback
port (43179) for its lifetime, so a second launch says troupe is already open instead of opening a competing window on the
same store. There is no native menu bar: Cmd/Ctrl+Q quits (saving the window state first), Cmd/Ctrl+plus/minus/0 zoom the
page, and F12 toggles the web inspector where the platform supports it (debug builds everywhere; release builds except
macOS, where the inspector needs private APIs). A missing platform web view raises a native message box instead of a
silent exit. Desktop invocations are audited on the `desktop` surface.

## The MCP surface

`troupe mcp` runs a JSON-RPC `stdio` server with five tools that read the registry:
`troupe_groups`, `troupe_capabilities`, `troupe_describe`, `troupe_invoke`, `troupe_doctor`.
The tool list is a constant: a capability added to the registry is discoverable and invocable
with no change to the server. The server discards any actor it is handed and installs an
agent, refuses every gated capability, and returns the plan, the token and a `next_step`. See
[`mcp.md`](mcp.md).

## Not yet built

- **Frame-accurate episode assembly.** `episode.produce` generates clips/stills and dialogue
  audio per episode; rendering an episode is the separate `episode.render` step
  (`troupe-projects`), which polls video shots and joins them with `video.concat`. It is not
  started automatically by `episode.produce` (see [`projects.md`](projects.md)).
- **Automatic video-job polling inside the series pipelines.** Video shots are submitted and
  returned as job ids; `media.job` downloads them, and `episode.render` polls them. The mini
  studio's `beat.generate` polls its own jobs (`poll`, `wait_seconds`), and `studio.reel`
  polls the single clip it submits; `episode.produce` does not poll (call `episode.render`).
- **A dedicated face-swap, upscaling or matting model.** The creative tools are edit-model
  prompts (see [`guide.md`](guide.md)).
- **Trained identity.** A persona or character pack is reference images and prompt blocks,
  not a trained model.
- **Settings that are not yet read**: `output_dir`, `use_ffmpeg`.
- **Provider-cost reconciliation beyond the estimate**: the ledger uses the cost OpenRouter
  reports when it reports one and the estimate otherwise. The mini studio records the BeatAPI
  Muse Video 2 rate ($0.01/s) as its estimate; it does not read BeatAPI's settled usage.
- **Separate lip-sync adapter**: `beat.generate` relies on Muse Video 2's native speaking
  video for `talking_anchor` beats and muxes the character's TTS voice over the assembled clip;
  there is no frame-accurate lip-sync step of its own.
- **A richer web app**: the composer and Generations, Assets, Characters, Scripts & clips,
  Projects (with automation), Providers, Hook formats and the tool pages are the working
  views. `troupe-app` shows the same pages. Some read endpoints (social status, individual
  scripts) still have no dedicated screen.
