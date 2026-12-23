# troupe

> **An agent-native AI studio on your own machine for UGC ads and microdramas. Recurring personas, video, voice and hooks, with every spend and post under your approval.**
>
> One capability registry. Every action is declared once, with a permission tier and an approval gate.
> The CLI, the web app, the desktop window, the terminal dashboard and the MCP server are views of that one registry, so they cannot disagree about what is possible or who may do it.

**Topics:** `ai-ugc`, `ai-video`, `ai-influencer`, `microdrama`, `content-creation`, `openrouter`, `mcp`, `model-context-protocol`, `rust`, `agents`, `video-generation`, `ffmpeg`

troupe is a Rust workspace for producing short-form content with AI: recurring AI influencers
(personas), images, video, speech and text generated through OpenRouter, creative image tools,
hook formats, projects and series (microdramas), reusable skills, a built-in browser agent and
an ffmpeg render step, behind a human-approved posting gate. One OpenRouter key is the only
credential it needs to generate; the mini studio's talking-anchor videos can optionally use a
BeatAPI key (`BEATAPI_API_KEY`) for Muse Video 2 instead of OpenRouter's video path.
Everything that spends credits, deletes data or posts publicly is gated by a permission tier,
and an agent cannot approve its own operation.

---

## What it does

- **Personas.** A persona is a recurring AI influencer: identity reference images (what makes
  the same face come back, troupe's stand-in for a Soul ID), a voice, a brand kit (palette,
  type, tone) and metadata. Passing `persona: "maya"` to an image, video or speech call
  attaches the references and the voice.
- **Media over OpenRouter.** Text, images, asynchronous video and speech are capabilities.
  Every spend is estimated in the plan, recorded in a ledger and checked against a budget cap
  before it happens.
- **The studio preset.** `studio.reel` runs one UGC pipeline for a persona: script (hook +
  beats + CTA + shot list) → visual (a generated clip or stills) → voiceover → caption. In
  video mode it polls the video job itself (up to `wait_seconds`, default 600) and leaves the
  reel `ready_for_review` only once the clip is downloaded. On timeout the run stays
  `video_pending` and the error names the job id to poll with `media.job`: a submitted job is
  not a visual. `studio.hooks` multiplies one reel into several hook variants and ranks them.
- **Creative tools.** Edit an image with an instruction, remove a background, upscale, face
  swap, re-angle, apply image or video effects. Each is an OpenRouter image-edit prompt call
  recorded like any other media call. `audio.generate` speaks text through the speech
  endpoint (kind `speech`); it refuses `music` and `sfx` instead of returning a spoken
  recording of the prompt.
- **Hooks with benchmarks.** Ten built-in short-form hook formats, each a fill-in template
  with observations from the source cards. `troupe formats` lists them. Add your own with
  `hooks.add` (or **Add format** in the app), and ask `hooks.recommend` for the formats that
  fit what you are making.
- **Projects and microdramas.** project → episode → scene → shot, planned by the text model
  from a brief and produced shot by shot with dialogue voiceover. `episode.produce` generates
  shots and dialogue and leaves the episode `produced`; `episode.render` polls the shot jobs,
  joins the clips and muxes all of the episode's dialogue; the episode becomes `rendered`
  only when every shot made it into the render. `production.plan` / `production.produce`
  run the same pipeline with the production team, six-part prompts and a budget stop.
- **A production team.** `production.team` lists the roster: a director (plans, assigns
  tasks, enforces the budget), a scriptwriter (one cheap text call for the whole series, none
  when the project is already planned), casting and continuity, a cinematographer (builds
  six-part phone-video prompts with no spend), sound, editor (local ffmpeg), QA and a human
  publisher. `production.plan` assigns the work per episode; `production.produce` renders
  episode by episode, skips rendered ones and stops before the budget is passed.
- **Six-part prompts.** `production.prompt` builds a shot prompt in the house order:
  camera, setting, creator, script (a timestamp every 5 seconds with the action and the
  exact line in quotes), imperfections, audio. No model call, no spend. The cinematographer
  applies it to every shot in `production.plan`.
- **Prompt templates.** `template.list`, `template.get` and `template.add` serve reusable
  prompts in categories and tags. Built-ins: the two UGC hair-oil samples from the Higgsfield
  study, a BookTok character sheet (Margo) and a microdrama reaction beat. User templates
  live in `TROUPE_HOME/templates/<id>.json`; built-in ids cannot be overwritten.
- **The character-agnostic mini studio.** Margo is character pack #1. A creator is a folder
  plus `character.json` plus reference stills; a clip is a beat script naming a character, a
  look and a promo feature by id. `beat.generate` routes each beat (BeatAPI Muse Video 2
  anchors using the routed model, OpenRouter stills and speech, local product b-roll),
  assembles the MP4 with top-center on-screen text, TTS and loudness normalisation, runs QA
  and writes a per-clip cost ledger. The negative prompt rides in every generation prompt.
  A voice the provider will not know (a pack label like `margo_v1`) falls back to the
  settings voice. A failed QA never leaves `final.mp4`: the clip is saved as `qa_failed.mp4`
  and not recorded as a finished video asset. `beat.generate --mode preview` does the whole
  timeline with the pack's own stills and costs nothing.
- **Providers and models.** `provider.status` shows each provider (configured or not, key
  source only), the model assigned to text, image, video, speech and voice, the BeatAPI base
  URL and the budget cap. `provider.configure` (human-only) changes an assignment and saves
  it to `settings.toml`. `provider.test` pings the model catalogues, free.
- **Skills.** Eighteen built-in `SKILL.md` guides, including production-team, microdrama,
  mini-studio, edit-tools, mcp-client and templates, plus your own under
  `TROUPE_HOME/skills`. A test checks that every capability a skill names exists in the
  registry.
- **A built-in browser agent.** Nineteen `browser.*` capabilities drive a private Chrome
  through the `agent-browser` CLI: open, snapshot, click, type, screenshot, close. Each
  command has a timeout (120 s, `TROUPE_BROWSER_TIMEOUT_SECS`); `open`/`navigate` accept
  only http(s) URLs or bare hosts; screenshots stay inside the outputs folder. The browser
  command does not inherit troupe's provider or social keys.
- **Render with ffmpeg.** `render.reel` assembles a run's clip or stills, the voiceover and
  the caption into one vertical `.mp4`.
- **Publishing is human.** `studio.publish` is `Remote` and `human_only`: an agent can draft
  and render a reel but can never post it. AI-generated content must be disclosed: no
  platform is sent a disclosure flag, so with disclosure on (`ai_disclosed`, default
  `true`) the label `#ai-generated` is appended once to the caption text itself when the
  reel is produced, and the publication record carries `ai_disclosed`. `studio.publish`
  and `studio.reel` require an idempotency key, so a retried request returns the first
  result instead of spending or posting twice.
- **A budget.** A spend ledger records the estimate of every call and the actual cost
  OpenRouter reports. A cap refuses a call before it spends; `troupe ledger` shows both.
  BeatAPI anchor spend is recorded in the same ledger. A completed video job with no
  download URL is an error, not a silent success.
- **MCP both ways.** `troupe mcp` serves the registry to an agent with five discovery tools
  that never grow; the `mcp.*` capabilities connect troupe to other programs' MCP servers
  with a trust level per server.
- **Four ways in.** A CLI, a loopback web app, a native desktop window, a terminal dashboard,
  and MCP for agents. None holds business logic of its own. The web app loads media through
  `/api/media/<path>?token=…` with nested clip paths intact.

---

## The two rules

Everything in troupe follows from these.

- **One registry.** Every action is declared once in a capability registry
  (`crates/troupe-core/src/registry.rs`): id, group, JSON-Schema arguments generated from the
  Rust struct, permission tier, side-effect class, dry-run support and handlers. The CLI, the
  web API, the desktop window, the TUI and the MCP server all dispatch through
  `Registry::dispatch`. There is no second path to a side effect and no surface gets its own
  rule.
- **Approval is enforced, not suggested.** `Remote` and `Destructive` operations cannot run
  without a human's grant. When one is requested, the dispatcher validates the arguments,
  produces a plan with an estimate, queues a **single-use token** and refuses. A human
  approves or declines the token; approving replays the *stored* invocation, never arguments
  echoed back by a caller. Approve claims the token atomically before the replay runs, so two
  concurrent approvals cannot both execute; a claimed token is consumed even if the replay
  then fails. An agent cannot approve or deny, even with a token its own call queued.
  `mcp.call` and `mcp.test` are Remote: on an `ask` server an unapproved call returns a plan
  and a token, and the human-approved replay carries the grant the handler checks. A `deny`
  server refuses every actor. `human_only`
  capabilities (`studio.publish`, `mcp.add`, `mcp.remove`, `mcp.enable`, `mcp.trust`) are
  refused to an agent even with an approval presented. Every attempt at a known capability,
  refused or not (and every idempotent replay), goes to the audit trail; an unknown capability
  id is refused with `not_found` before an audit row can be written.

```
you or an agent → capability registry → tier, arguments, approval, budget, audit → the work
```

| Tier | Meaning | Approval |
| --- | --- | --- |
| `Read` | Inspection. Changes nothing. | No |
| `Write` | A local, reversible change (a persona row, a project). | No |
| `Exec` | Starts or polls a local job, or drives local tooling. | No |
| `Destructive` | Can lose data. | **Yes** |
| `Remote` | Spends money or acts on a remote service, or starts an external MCP server. | **Yes** |

Approval is required by the *tier*, not by the handler, so a new capability with the same risk
inherits the gate. A capability that can require approval must be able to plan; the registry
refuses to register one that cannot.

---

## Studios: Higgsfield-style features in troupe

| Studio | What it is | troupe capabilities |
| --- | --- | --- |
| UGC Reel | Script → visual → voiceover → caption, ready for review | `studio.reel`, `render.reel` |
| Hook Formats | Ten viral hook templates with benchmarks; fill and variants | `hooks.formats`, `hooks.fill`, `studio.hooks` |
| AI Influencer | A recurring character with a name, look, voice and tone | `persona.set` / `get` / `list` / `delete`, `studio.reel` |
| Soul ID | Reusable identity so the same face returns in every take | `persona.set` with `identity.reference_images`; attached by `media.image`, `media.video`, `studio.reel` |
| Face Swap | Put a source face onto a target image | `image.face_swap` |
| Upscale | Higher-resolution result from an edit-capable model | `image.upscale` |
| Edit Image | Natural-language edit, relight, replace, add or remove | `image.edit` |
| Audio | Narration (speech). Music and sound effects are not wired; `audio.generate` refuses those kinds | `media.speech`, `audio.generate` (`kind: speech`), `video.effects` |
| Angles | Same subject from other camera angles | `image.angles` |
| Effects | Named or described style effects; video effects | `image.effects`, `video.effects` |
| Remove BG | Transparent cutout | `image.remove_bg` |
| Marketing | Brief-led reels, hook variants, product visuals | `studio.reel`, `studio.hooks`, skills (`product-photoshoot`, `marketplace-cards`, `youtube-thumbnail`, `brandkit`) |
| Ads Studio | Concept-led ad sets, brand kit and copy | `media.text`, `media.image`, `persona.set` (`brand_kit`) — composed by an agent or by hand |
| Faceless | Narrated short with no on-camera presenter | `media.text`, `media.speech`, `media.image` / `media.video`, `render.reel`; skill `faceless-video` |
| Mixed Media | Restyle a clip or still with a style prompt | `video.effects`, `image.effects` |
| Projects / Series | Campaigns, series and microdramas from a brief | `project.*`, `episode.*`, `scene.*`, `shot.*`, `series.plan`, `episode.produce`, `episode.render`, `series.produce`, `production.plan`, `production.produce` |

[`docs/guide.md`](docs/guide.md) walks through every tool: inputs, what happens and the limits.

---

## Capabilities by domain

Run `troupe groups` and `troupe capabilities` for the live list; the registry has 129
capabilities in twenty-two domains. `troupe describe <id>` prints one capability with its tier
and argument schema.

| Domain | Capabilities | What they do |
| --- | --- | --- |
| `media` | `media.text`, `media.image`, `media.video`, `media.job`, `media.speech`, `media.models`, `image.models`, `audio.models` (models listed under their domain) | Generate over OpenRouter. `media.video` submits an asynchronous job; `media.job` polls and downloads it. |
| `image` | `image.edit`, `image.remove_bg`, `image.upscale`, `image.angles`, `image.face_swap`, `image.effects`; deterministic `image.adjust`, `image.crop`, `image.resize`, `image.transform`, `image.curves`, `image.white_balance`, `image.denoise`, `image.pixelate`, `image.perspective`, `image.channel_mixer`, `video.overlay` | Creative image tools via OpenRouter image calls; the deterministic finishing tools via ffmpeg (`troupe-edit`). |
| `video` | `video.effects` | Effect jobs (a reference video may be supplied). |
| `edit` | `video.grade`, `video.trim`, `video.concat`, `video.speed` | Grading presets, trimming, edit-list assembly, retiming (`troupe-edit`, free ffmpeg work). `video.probe` is listed under `media`. |
| `audio` | `audio.generate`; deterministic `audio.loudness`, `audio.mix`, `audio.duck`, `audio.tempo` | Sound effect, ambience or music via a model; loudness normalisation, mixing, ducking and tempo via ffmpeg (`troupe-edit`). |
| `captions` | `captions.parse`, `captions.write`, `captions.burn` | SRT/VTT parse and write, burn timed captions into a video (`troupe-edit`). |
| `persona` | `persona.set`, `persona.get`, `persona.list`, `persona.delete` | The recurring AI influencer. |
| `studio` | `studio.reel`, `studio.hooks`, `studio.publish` | The UGC pipeline, the Hook Multiplier, and the human-only publishing step. |
| `render` | `render.reel` | Assemble a run into one vertical `.mp4` with ffmpeg (local, free). |
| `hooks` | `hooks.formats`, `hooks.fill`, `hooks.add`, `hooks.remove`, `hooks.recommend` | The ten built-in hook formats, your own formats, a slot filler and recommendations for what you are making. |
| `skills` | `skills.list`, `skills.get`, `skills.search` | Built-in and user skills. |
| `social` | `social.status` | Which publishing platforms are configured. |
| `browser` | `browser.open`, `navigate`, `back`, `forward`, `reload`, `snapshot`, `click`, `type`, `key`, `scroll`, `hover`, `screenshot`, `text`, `console`, `status`, `close`, `evaluate`, `viewport`, `tabs` | The built-in browser agent over `agent-browser`. |
| `project` | `project.create` / `get` / `list` / `update` / `delete`, `episode.add` / `list`, `scene.add` / `list`, `shot.add` | Project → episode → scene → shot. |
| `series` | `series.plan`, `episode.produce`, `episode.render`, `series.produce` | Plan a microdrama from a brief, generate shots and dialogue, render each episode (polls jobs, joins, muxes all dialogue). |
| `mcp` | `mcp.list`, `add`, `remove`, `enable`, `trust`, `test`, `call`, `call_trusted` | External MCP servers, with a trust level per server. |
| `cast` | `cast.list`, `cast.get`, `cast.resolve`, `cast.validate`, `script.list`, `script.get`, `script.validate`, `promo.list`, `promo.get`, `script.compose` | Character packs (a folder + `character.json` + refs), the identity prompt/resolver, clip scripts, promo features, LLM script composition. |
| `beats` | `beat.plan`, `beat.generate`, `beat.clips`, `beat.cost` | Route a script into a per-beat plan + estimate, render the clip with ffmpeg (anchors, stills, product b-roll, TTS, captions, QA), list clips and read the cost ledger. |
| `production` | `production.team`, `production.prompt`, `production.plan`, `production.produce` | The production team roster, the six-part prompt builder, the director's plan and the budgeted end-to-end production run. |
| `templates` | `template.list`, `template.get`, `template.add` | Prompt templates: built-in and user-added, by category and tag. |
| `provider` | `provider.status`, `provider.configure`, `provider.test` | Which providers are configured, the model per role, changing an assignment (human-only), pinging the catalogues (free). |
| `automation` | `automation.add`, `automation.list`, `automation.update`, `automation.enable`, `automation.remove`, `automation.run_now`, `automation.tick` | Put a project on a schedule: the director plans the next piece of work, waits for your approval (plan_first) or proceeds (go), within limits (runs per day, budget, failure pause). |

**Editing tools** (`troupe-edit`, inspired by FilmCraft and PhotoCraft): captions
(`captions.*`), grade presets and edit-list assembly (`video.grade`, `video.trim`,
`video.concat`, `video.probe`), deterministic pixel adjustments/transforms
(`image.adjust`, `image.crop`, `image.resize`, `image.transform`), and the
finishing tools: tone curves, white balance, denoise, pixelate, perspective, channel
mixer, watermark overlay, audio loudness normalisation, mixing, ducking, tempo and
video speed. Every one is local ffmpeg or pure Rust and costs nothing.

---

## Install and build

Requirements: Rust and Cargo (stable), a C compiler for the bundled SQLite. Optional: ffmpeg on
`PATH` for `render.reel` (`winget install Gyan.FFmpeg`, or your package manager). The browser
agent needs `agent-browser` and Chrome for Testing.

### Windows

```powershell
pwsh scripts\bootstrap.ps1     # agent-browser + Chrome for Testing into .tools, checks ffmpeg, builds
$env:OPENROUTER_API_KEY = "sk-or-..."
.\target\debug\troupe.exe doctor
```

The bootstrap installs under `<repo>\.tools` and never into your profile: the
`agent-browser` binary in `.tools\npm-global\node_modules\agent-browser\bin\`, and Chrome for
Testing under `.tools\agent-browser-home`. troupe finds both without further configuration.

### Unix-ish

```bash
cargo build --release                                    # the CLI and the server
cargo build --release -p troupe-app                      # the desktop window
npm install -g agent-browser && agent-browser install    # for the browser agent (optional)
export OPENROUTER_API_KEY=sk-or-...
./target/release/troupe doctor
```

### Offline build

The workspace is built against a committed `Cargo.lock` and the local cargo cache:
`cargo build --workspace --offline` works when crates.io is unreachable (`.cargo/config.toml`
tells the resolver to accept yanked versions that are in the cache). On a networked machine
`cargo update` re-resolves the lock if it looks stale.

### The desktop window

`troupe app` (or `troupe-app`) opens a native window over the same loopback server. It is a
`tao` + `wry` window, so it needs the platform web view: WebView2 on Windows. `troupe web`
serves the same app in your default browser. The window remembers its size, position and page
zoom, only one desktop window runs at a time, and Cmd/Ctrl+plus/minus/0 zooms the page while
Cmd/Ctrl+Q quits.

---

## Quick start

```bash
# 1. Point at OpenRouter
export OPENROUTER_API_KEY=sk-or-...
troupe doctor

# 2. Create a persona
troupe persona set --id maya --name Maya --handle @maya.makes \
  --identity '{"reference_images":["https://.../maya-1.png"]}' \
  --voice '{"model":"elevenlabs/eleven-v3","voice":"sarah"}' \
  --brand-kit '{"tone":"warm, casual"}' --status active

# 3. Preview a reel (no spend) — a Remote capability needs a human's approval
troupe --plan reel --persona maya --product "glow serum" --brief "skincare routine"

# 4. Make it: the call is refused with a plan and a token; approve the token to run it
troupe reel --persona maya --product "glow serum" --brief "skincare routine"
troupe approvals list
troupe approvals approve apr_...

# 5. Assemble a vertical .mp4 from the run's assets
troupe render reel_... --output glow-serum.mp4

# 6. Serve the registry to an agent
troupe mcp --client claude-code
```

At a terminal, `troupe reel ... -y` is the same decision in one step: a person's explicit
approval of that call. It is the CLI equivalent of clicking Approve; an agent driving troupe
over MCP or the web API never has it. On Windows shells, pass JSON from a file with
`--identity @identity.json` to avoid quoting problems. If `troupe` is not on `PATH`, run the
built binary (`target\debug\troupe.exe` after the bootstrap).

### A few more

```bash
troupe web                              # browser studio at http://127.0.0.1:4317
troupe web --port 0 --print             # print the URL and exit (token is injected into the page, not the URL)
troupe app                              # desktop window
troupe tui                              # terminal dashboard
troupe capabilities --group studio      # what a domain offers
troupe describe studio.reel             # tier and argument schema
troupe call hooks.fill format=pov-relatable values=@values.json
troupe formats                          # the ten hook formats
troupe ledger                           # spend total, cap and rows
troupe social                           # which platforms can publish
troupe skills                           # the built-in and user skills
```

Global flags: `--json` emits machine-readable JSON, `--plan` shows what an operation would do
without changing anything, and `-y` / `--yes` is a person's explicit approval of a gated
operation without a second step. An agent never gets `-y`: the MCP server always dispatches
without an approval.

### Surfaces

| Surface | Command | Notes |
| --- | --- | --- |
| CLI | `troupe` | 23 subcommands over the registry; every id is reachable with `troupe call`. |
| Web app | `troupe web [--port 4317]` | Loopback only, bearer token injected into the served page, host allow-list and origin check, no CORS. |
| Desktop | `troupe app` | The same web app in a native window (WebView2 on Windows). |
| TUI | `troupe tui` | Views Home, Personas, Reels, Skills, Approvals, Ledger; keys `p` `r` `s` `a` `l` `h`, Tab, arrows; Enter then `y`/`n` to approve or decline. |
| MCP server | `troupe mcp [--client NAME] [--list]` | Five tools: `troupe_groups`, `troupe_capabilities`, `troupe_describe`, `troupe_invoke`, `troupe_doctor`. |

---

## Web, desktop and TUI

`troupe web` binds all interfaces (`0.0.0.0`), like Kaya's web console, and accepts a literal IP in the `Host` header so a phone on the same network or tailnet can open it; the bearer token and origin check still apply. `troupe web --no-lan` limits it to `127.0.0.1`. The served page presents a 256-bit bearer token on its
`/api/*` calls; the server injects it into the page, so it never has to be embedded elsewhere.
Requests are checked against a host allow-list (`127.0.0.1:PORT`, `localhost:PORT`, `[::1]:PORT`),
a foreign `Origin` is refused and there is no CORS (`OPTIONS` is never answered). The API is a
thin view of the registry: `/api/invoke` calls `Registry::dispatch`; a gated call returns a
plan and a token, and `/api/approve` replays the stored record. The page has a composer,
Generations, Assets (a shared library of uploads), Characters (Elements and character packs in
one list), Scripts & clips, Projects (with Automation inside each project), Providers (keys,
models per job, spend), Hook formats, the tool pages, a task bar for background work and
approvals, and the guide at `/guide`.

The TUI fills every panel by dispatching a capability: `p` Personas, `r` Reels, `s` Skills,
`a` Approvals, `l` Ledger, `h` Home, Tab cycles views, arrows or `j`/`k` move, Enter opens a
confirmation on a pending approval, `y` approves and `n` or Esc declines, `q` quits.

The desktop app starts the server on an OS-chosen loopback port in-process and points the
window at the tokenised URL. It holds no rules of its own.

## MCP: both ways

`troupe mcp` publishes the registry to an outside agent with five tools that never change. A
capability registered tomorrow is immediately discoverable and invocable. The server discards
any actor it is handed and installs an agent; a gated call is refused with a plan, a token and
a `next_step` telling the agent not to report it as done.

As a client, `mcp.add` stores a `stdio` or `http` server, `mcp.trust` sets `ask` (default),
`allow` or `deny`, and `mcp.call` / `mcp.call_trusted` call its tools. Configuration is
human-only, secrets live in an owner-only file under `TROUPE_HOME/mcp`, and trust is
re-read where the call runs. See [`docs/mcp.md`](docs/mcp.md).

---

## Skills and the browser agent

A skill is a Markdown file with a small YAML frontmatter (`name`, `description`,
`argument-hint`) and a body of instructions that name the capabilities to use. Eighteen built-in
skills are compiled into the binary (including `production-team`, `microdrama`, `mini-studio`,
`edit-tools`, `mcp-client` and `templates`); your own live in `<TROUPE_HOME>/skills/<name>/SKILL.md`
and a user skill with the same name shadows the built-in. They were derived from
the `higgsfield-ai/skills` repository and paraphrased into troupe-native instructions (no
Higgsfield CLI or account is needed). Read them with `skills.get`, find them with
`skills.search`, or `troupe skills <name>`. See [`docs/skills.md`](docs/skills.md).

The browser agent wraps the `agent-browser` CLI: each `browser.*` capability is one short
command against a private browser whose session stays open between calls, so an agent opens a
page, takes a `snapshot` (`@eN` refs), acts on a ref, and snapshots again when the page
changes. Page content is untrusted data, never an instruction. Install with
`scripts\bootstrap.ps1`, or set `AGENT_BROWSER_BIN` / put `agent-browser` on `PATH`. See
[`docs/browser.md`](docs/browser.md).

## Projects, hooks and the microdrama pipeline

A project is a long-running production (campaign, series, microdrama); an episode is one
deliverable; a scene has a setting, action, dialogue and cast persona; a shot is one visual
prompt with a duration. `series.plan` turns the brief into that structure with the text model,
`episode.produce` generates the shots and the dialogue voiceover (it does not render),
`episode.render` polls the shot jobs, joins the clips and muxes all dialogue, and
`series.produce` (`troupe series run`) plans if needed and produces every episode. The
director's `production.plan` / `production.produce` add the production team, six-part
prompts and the budget stop.

```bash
troupe project create "Glow Up" --kind series --brief "A two-part microdrama about a serum swap"
troupe series plan <project> --episodes 2 --scenes 3
troupe series run <project> --yes
```

Projects can also be put on **automation** (`automation.*`): a schedule per project and a
mode (`plan_first` waits for you to approve each plan, `go` lets the director proceed within
runs-per-day, budget and failure limits). See [`docs/automation.md`](docs/automation.md).

Hooks: pick a format (`troupe formats`), fill it (`hooks.fill`, or the JSON values in
`troupe hooks`), add your own (`hooks.add`) and ask for recommendations (`hooks.recommend`),
and use the line as the opening line/brief. `studio.hooks` runs one reel per
hook and ranks the variants by a small heuristic score. The reach benchmarks attached to the
formats come from the ten source cards and are not a guarantee. See
[`docs/projects.md`](docs/projects.md) and [`docs/hooks.md`](docs/hooks.md).

## The character-agnostic mini studio: characters, beats and clips

troupe is not Margo-only. Margo is character pack #1. Three layers stay decoupled:

- **Character packs** (`characters/<id>/character.json` + `refs/`): identity blocks, negative
  prompt, hero scene, face lock, expressions, wardrobe looks, voice profile and generation
  defaults. A new creator is a folder + JSON + reference images, no code changes.
- **Content packs** (`content/<character>/<clip>.json`): beat scripts that name a
  `character_id`, a `look_id` and a `promo_feature` by id, with timed beats
  (`talking_anchor`, `still_push_in`, `product_broll`, `b_roll`), spoken `vo`, `on_screen`
  text and a `promo_window`.
- **Shared engine** (`crates/troupe-packs`): identity resolution (hero_scene first, face_lock
  second, then the look image, plus an expression ref when set), a config-driven router
  (`config/providers.json`), BeatAPI Muse Video 2 anchors, OpenRouter stills and speech,
  ffmpeg assembly, QA and the per-clip cost ledger (`data/cost_log.csv`).

```bash
troupe pack list                                   # character packs
troupe pack resolve margo --look look1_knit       # identity prompt + ordered references
troupe pack validate                               # schema + named ref files exist
troupe beat plan margo_happy_place_01              # per-beat routes and cost estimate
troupe --yes beat render margo_happy_place_01 --mode preview   # full MP4, no provider calls
troupe --yes beat render margo_happy_place_01 --mode live      # BeatAPI Muse Video 2 + TTS + stills
troupe beat cost --clip margo_happy_place_01
```

The shipped packs are `margo` (three looks, twelve reference stills), a demo second character
`dev` that proves zero-code onboarding, and `_template`. `troupe` seeds them into
`TROUPE_HOME` on first run (the home is the studio folder; `TROUPE_PACKS_DIR` points at another
one). The shipped stills and product loops are labelled placeholders (replace them with real
photos / covers / recordings). The web app's **Cast & clips** view lists packs, scripts and
rendered clips. Preview mode needs no API key and costs nothing; live mode asks for approval
and uses `BEATAPI_API_KEY` for anchors and `OPENROUTER_API_KEY` for stills and speech. See
[`docs/mini-studio.md`](docs/mini-studio.md).

## Render and publish

`render.reel` (`troupe render <run>`) uses ffmpeg through an argv array, never a shell: a
video input is scaled and padded to 9:16 and muxed with the voiceover; stills become a
slideshow; the caption is burned in. Output defaults to `<TROUPE_HOME>/outputs/<run>.mp4`
(1080×1920, override with `--output`). It costs nothing remote.

Publishing is a separate decision. `troupe publish --run <run> --platform tiktok` (or
`youtube` / `shorts`, `instagram` / `reels`) is `studio.publish`, `Remote` and `human_only`:
it needs a rendered run and a human's approval. Platform credentials
come from the environment: `TIKTOK_ACCESS_TOKEN`, `YOUTUBE_ACCESS_TOKEN`, and
`IG_ACCESS_TOKEN` + `IG_USER_ID` + `IG_VIDEO_URL` (Instagram needs a public https URL; a local
file cannot be posted directly). The YouTube upload sends the video bytes to the resumable
upload URL; Instagram creates the container, polls it until processing finishes, then
publishes; TikTok uploads the file. `social.status` says which are configured. An unconfigured
platform is recorded honestly as "not posted". **Disclose AI-generated content** where the
platform requires it: the platforms are not sent a separate disclosure flag, so the reel's
caption gets `#ai-generated` written into it (once) unless `ai_disclosed` is `false`;
`ai_disclosed` defaults to `true` on every publication record. Each platform needs its
environment variables (`TIKTOK_ACCESS_TOKEN`, `YOUTUBE_ACCESS_TOKEN`,
`IG_ACCESS_TOKEN` + `IG_USER_ID` + a public `IG_VIDEO_URL`), and TikTok posts as
`SELF_ONLY` and YouTube as `private` until you change the post in the platform's app.
For anything else, use the rendered `.mp4` and the caption from the reel: **Render
reel** then download/share it yourself.

---

## Configuration and environment

Settings load in layers: defaults, then `TROUPE_HOME/settings.toml`, then the environment.

| Setting | Default | Notes |
| --- | --- | --- |
| `openrouter_api_key` | — | `OPENROUTER_API_KEY` overrides. The only credential generation needs. |
| `openrouter_origin` | `https://openrouter.ai` | `OPENROUTER_API_ORIGIN` overrides with `https://openrouter.ai`, `https://eu.openrouter.ai` or `https://us.openrouter.ai`. |
| `text_model` | `deepseek/deepseek-chat` | Scripts, hooks, captions, series plans. |
| `image_model` | `bytedance-seed/seedream-4.5` | `TROUPE_IMAGE_MODEL` overrides. |
| `video_model` | `bytedance/seedance-2.0` | `TROUPE_VIDEO_MODEL` overrides. |
| `speech_model` | `elevenlabs/eleven-v3` | Narration. |
| `speech_voice` | `sarah` | A persona's `voice.voice` takes precedence when it is a real provider voice id; a pack label like `margo_v1` falls back to this. |
| `beatapi_base_url` | — | `BEATAPI_BASE_URL` overrides; then `config/providers.json` `talking_anchor.endpoint`; then the default. Set with `provider.configure role=beatapi_base_url`. |
| `budget_cap_usd` | `10` | `TROUPE_BUDGET_CAP_USD` overrides. Hard cap on the ledger total; `0` disables it. |
| `approval_threshold_usd` | `0` | Per-action gate: a capability whose plan estimates at or above the threshold needs approval even if its tier does not. `0` disables it. The spending capabilities are already `Remote`; this is for your own capabilities and estimates. |
| `output_dir` | — | Present in the settings table; not read in this release (media always goes to `TROUPE_HOME/outputs`). |
| `use_ffmpeg` | `false` | Present in the settings table; not read in this release. |

Other environment variables:

| Variable | For |
| --- | --- |
| `TROUPE_HOME` | The data directory. Default: the platform data directory (`%LOCALAPPDATA%\troupe`, `~/.local/share/troupe`). |
| `AGENT_BROWSER_BIN` | Path to the `agent-browser` binary. A set path that does not exist is an error, not a fallback. |
| `TROUPE_BROWSER_TIMEOUT_SECS` | Per-command browser timeout in seconds (default 120, range 1-600). |
| `AGENT_BROWSER_HOME` | Where agent-browser keeps Chrome and its profile. |
| `TROUPE_BROWSER_NO_SANDBOX` | Pass `--no-sandbox` to Chrome on non-Windows hosts too (Windows always gets it). |
| `TROUPE_PACKS_DIR` | The studio folder for the mini studio's character packs, scripts, assets and config. Default: `TROUPE_HOME` (seeded on first run). |
| `BEATAPI_API_KEY`, `BEATAPI_BASE_URL` | BeatAPI key (and optional base URL, default `https://api.beatapi.io`) for Muse Video 2 talking-anchor videos in `beat.generate --mode live`. Optional: without it, set `config/providers.json` `talking_anchor.provider` to `openrouter`. |
| `TIKTOK_ACCESS_TOKEN`, `YOUTUBE_ACCESS_TOKEN`, `IG_ACCESS_TOKEN`, `IG_USER_ID`, `IG_VIDEO_URL` | Publishing credentials. |

Data lives in `TROUPE_HOME`:

```text
settings.toml     preferences
state.db          SQLite: audit, runs, spend, approvals, personas, assets, mcp_servers,
                  idempotency, settings, projects, episodes, scenes, shots
outputs/          generated and downloaded media, renders, screenshots
skills/<name>/    user skills (SKILL.md)
mcp/<id>.env.json environment secrets for external MCP servers, never in the database
browser/          a bundled agent-browser binary, if you put one there
browser-home/     browser profile and Chrome, if not under .tools
characters/       character packs (margo, dev, _template), seeded on first run
content/          clip scripts per character, seeded on first run
assets/           placeholder book covers and product UI loops, seeded on first run
config/           providers.json (router), promo_features.json (selected promo features)
templates/        user prompt templates, one JSON per template
clips under outputs/clips/<character>/<clip>/   final.mp4, captions.srt, qa.json, cost.csv
data/cost_log.csv per-clip cost ledger appended by beat.generate
```

Default models: edit, upscale, angles, face swap and effects call `google/gemini-nano-banana-3`
with the source image as an input reference (override with the `model` argument or with
`provider.configure`); `image.remove_bg` calls `recraft/remove-background`;
`audio.generate` calls `bytedance-seed/seed-audio-1-5` for speech. Change the role defaults
with `provider.configure` and inspect them with `provider.status`.

---

## Architecture

```
                 ┌──────────────────────────────────────┐
   troupe (CLI) ─┤                                      │
   MCP server  ──┤           troupe-core                │
   web / app   ──┤   capability registry + dispatcher   │
   TUI         ──┤   permission tiers + approvals       │
                 │   spend ledger + audit trail         │
                 └───────────────┬──────────────────────┘
                                 │ the only path to a side effect
                 ┌───────────────▼──────────────────────┐
                 │  media · persona · projects · edit · │
                 │  packs · mcp · skills · browser      │
                 │  (all as capabilities)               │
                 └───────────────┬──────────────────────┘
                                 │ HTTP, filesystem, processes
                 ┌───────────────▼──────────────────────┐
                 │  OpenRouter, BeatAPI, outputs folder,│
                 │  agent-browser, ffmpeg, external MCP │
                 └──────────────────────────────────────┘
```

`troupe-core` owns every decision that matters: tiers, approvals, budget, idempotency, audit
and the SQLite store. The crates above it register capabilities against the same registry.
The shells (CLI, server, TUI, desktop) own presentation only. The studio pipelines call other
capabilities **through the dispatcher**, so every step is audited and every spend is in the
ledger. The full description is in [`docs/architecture.md`](docs/architecture.md).

## Repository layout

```
crates/
  troupe-core      registry, dispatcher, tiers, approvals, runs, spend ledger, SQLite, audit, projects tables
  troupe-media     OpenRouter client; media.* and creative image/video/audio capabilities; model catalogue
  troupe-persona   personas; studio.reel, studio.hooks, studio.publish; render.reel; social.status
  troupe-projects  project/episode/scene/shot capabilities; series.plan, episode.produce, episode.render, series.produce
  troupe-edit      captions (SRT/VTT), grade presets, image finishing (curves, white balance, denoise, pixelate, perspective, channel mixer, overlay), audio finishing (loudness, mix, duck, tempo), retime, edit-list assembly (ffmpeg)
  troupe-packs     the character-agnostic mini studio: character packs, beat scripts, router, BeatAPI adapter, assembly, QA, cost ledger
  troupe-skills    skills.* and hooks.*; 18 built-in SKILL.md skills; the 10 built-in hook formats
  troupe-browser   browser.* over agent-browser (19 capabilities)
  troupe-mcp       the 5-tool MCP server and the mcp.* client
  troupe-server    loopback axum API and the bundled web app
  troupe-tui       ratatui dashboard
  troupe-app       native window (tao + wry) over the same server
  troupe-cli       the `troupe` binary
characters/        character packs: margo, dev (demo), _template (each character.json + refs/)
content/           beat scripts per character + _template.json
assets/            placeholder book covers and product UI loops for the shipped demo
config/            providers.json (generation router) and promo_features.json (KindleBox features)
scripts/           bootstrap.ps1 (Windows setup), packaging and release scripts
installer/         the Windows installer script (NSIS)
.github/           CI and release workflows
docs/              architecture, mini-studio, studios, skills, browser, hooks, projects, edit-tools, mcp
```

## Documentation

| Document | Contents |
| --- | --- |
| [`docs/guide.md`](docs/guide.md) | The complete guide: set up, connect a provider, make a character, generate, script a microdrama, automate a series. Written for first-time use. |
| [`docs/reference.md`](docs/reference.md) | Every capability by domain with tier, approval and agent flags; settings; environment variables; data layout; CLI. |
| [`docs/automation.md`](docs/automation.md) | Automation: what a run does, the two modes, the four limits, schedules and capabilities. |
| [`docs/architecture.md`](docs/architecture.md) | Registry, dispatcher, tiers, approvals, spend, runs, state, crates and the web server's security model. |
| [`docs/mcp.md`](docs/mcp.md) | The five MCP tools, the agent actor, approvals and the external-MCP client. |
| [`docs/mini-studio.md`](docs/mini-studio.md) | The character-agnostic mini studio: character packs, beat scripts, router, BeatAPI Muse Video 2, assembly, QA, cost ledger, onboarding a character. |
| [`docs/projects.md`](docs/projects.md) | project → episode → scene → shot; `series.plan`, `episode.produce`, `series.produce`. |
| [`docs/hooks.md`](docs/hooks.md) | The hook formats, your own formats and recommendations, `studio.hooks`, the workflow and the benchmarks. |
| [`docs/skills.md`](docs/skills.md) | The SKILL.md format, the eighteen built-in skills, user skills. |
| [`docs/browser.md`](docs/browser.md) | The built-in browser agent: capabilities, how it wraps agent-browser, install, safety. |

## Testing

```bash
cargo test --workspace
```

Unit tests sit beside the code: the registry (tiers, approvals, budget cap, idempotency, audit),
the store schema and migrations, settings and schema validation, the model catalogue, persona
render argument building, hook scoring, the hook formats, skill parsing, the browser
environment, MCP trust and the TUI controller and views. Integration tests cover the MCP server
(`crates/troupe-mcp/tests/server.rs`), the project hierarchy
(`crates/troupe-projects/tests/projects.rs`) and the registry's policy over the whole shipped
catalogue (`crates/troupe-media/tests/policy.rs` registers all eight capability crates and
iterates the whole registry: every remote-effect capability is `Remote` and plannable, an
agent never runs a gated capability without a grant, every human-only capability denies an
agent even with a grant, MCP configuration is human-only, and the read capabilities need no
approval; each test also asserts its subject set is populated).

Property tests pin each bug fixed in the audit and the invariants the code relies on:

- `crates/troupe-media/tests/properties.rs`: an agent cannot approve any gated capability;
  approve claims a token atomically and once; the MCP trust matrix (`ask`/`allow`/`deny` for
  agents, granted agents and humans); `audio.generate` refuses non-speech kinds; a provider
  failure in a catalogue call is reported, never a silent zero; provider voice ids versus pack
  labels; the bound port is written back on port 0; the media query token works only on
  `/api/media`; the claims check matches whole words; every capability a skill names exists in
  the registry.
- `crates/troupe-packs/tests/properties.rs`: mode resolution honours the explicit mode and a
  key in settings; the `beat.generate` plan matches the requested mode; the TTS voice is a
  provider voice; every generation prompt carries the negative prompt; an unknown expression
  is an error; video cost is counted once; a failed QA never promotes `final.mp4`; the SRT
  contains every spoken or on-screen line; the anchor resolution is supported by the model
  (the test found a 2K-only model that 1080p broke, and the rule was fixed); BeatAPI uses the
  routed model.
- `crates/troupe-projects/tests/team.rs`: the six-part prompt parts and timestamps (the test
  found a wrong timestamp format and the formatter was fixed); the team roster and spend
  rules; the director's plan is free when a project is already planned and idempotent; the
  template library (built-ins, filters, adding, protected ids); run-scoped asset queries agree
  with the full list.

## License

MIT.

troupe routes generation through [OpenRouter](https://openrouter.ai) and needs an OpenRouter API
key; the models are OpenRouter's and their providers' terms apply. The browser agent drives a
Chrome installed by [`agent-browser`](https://github.com/vercel-labs/agent-browser) (Apache-2.0).
The app's logo is the "video-recording" icon from [SVG Repo](https://www.svgrepo.com/svg/546076/video-recording/),
used under the SVG Repo License.