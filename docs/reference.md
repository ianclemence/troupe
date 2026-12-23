# Reference

Every capability, grouped by domain. `troupe capabilities` prints this list live; `troupe describe <id>` prints one capability's arguments, tier and flags.

troupe 129 capabilities in 22 domains. The full argument list for each capability comes from the binary, so this page lists the ids and tiers only.

## Tiers

| Tier | Approval | Meaning |
| --- | --- | --- |
| `read` | no | Inspection; changes nothing. |
| `write` | no | A local, reversible change. |
| `exec` | no | Runs local tooling or a local job. |
| `destructive` | yes | Can lose data. |
| `remote` | yes | Spends money or acts on a remote service. |

A capability marked `human-only` is refused to an agent even with an approval. `agent` shows whether an agent may call it at all.

## Capabilities by domain

### audio (6)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `audio.duck` | exec | no | yes | Duck a music bed under a voice-over (sidechain compression) |
| `audio.generate` | remote | yes | yes | Generate speech audio from text |
| `audio.loudness` | exec | no | yes | Normalise audio loudness to a target LUFS (two-pass EBU R128) |
| `audio.mix` | exec | no | yes | Mix several audio tracks with per-track gain and delay |
| `audio.models` | read | no | yes | List speech and audio models |
| `audio.tempo` | exec | no | yes | Change an audio file's tempo without changing its pitch |

### automation (7)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `automation.add` | write | no | yes | Put a project on automation |
| `automation.enable` | write | no | yes | Pause or resume an automation |
| `automation.list` | read | no | yes | List project automations |
| `automation.remove` | write | no | yes | Remove an automation |
| `automation.run_now` | write | no | yes | Run an automation once, now |
| `automation.tick` | exec | no | yes | Run every automation that is due |
| `automation.update` | write | no | yes | Change an automation |

### beats (4)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `beat.clips` | read | no | yes | List rendered beat clips |
| `beat.cost` | read | no | yes | Read the per-clip cost ledger |
| `beat.generate` | remote | yes | yes | Generate and assemble a clip from a beat script |
| `beat.plan` | read | no | yes | Route a clip script into a per-beat plan |

### browser (19)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `browser.back` | exec | no | yes | Go back in browser history |
| `browser.click` | exec | no | yes | Click an element |
| `browser.close` | exec | no | yes | Close the browser |
| `browser.console` | read | no | yes | Read the browser console errors |
| `browser.evaluate` | exec | no | yes | Run JavaScript in the page |
| `browser.forward` | exec | no | yes | Go forward in browser history |
| `browser.hover` | exec | no | yes | Hover an element |
| `browser.key` | exec | no | yes | Press a key |
| `browser.navigate` | exec | no | yes | Navigate the browser to a URL |
| `browser.open` | exec | no | yes | Open a URL in the browser |
| `browser.reload` | exec | no | yes | Reload the current page |
| `browser.screenshot` | exec | no | yes | Take a screenshot |
| `browser.scroll` | exec | no | yes | Scroll the page |
| `browser.snapshot` | read | no | yes | Read the page as a ref-annotated tree |
| `browser.status` | read | no | yes | Report the browser's state |
| `browser.tabs` | exec | no | yes | Manage browser tabs |
| `browser.text` | read | no | yes | Read the page's visible text |
| `browser.type` | exec | no | yes | Type into an input |
| `browser.viewport` | exec | no | yes | Set the browser viewport size |

### captions (3)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `captions.burn` | exec | no | yes | Burn a caption file into a video |
| `captions.parse` | read | no | yes | Parse an SRT or VTT caption file |
| `captions.write` | write | no | yes | Write captions as SRT or VTT |

### cast (11)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `cast.get` | read | no | yes | Read a character pack |
| `cast.list` | read | no | yes | List character packs |
| `cast.resolve` | read | no | yes | Resolve a character + look into prompts and references |
| `cast.sync` | write | no | yes | Sync character packs into Characters |
| `cast.validate` | read | no | yes | Validate character packs |
| `promo.get` | read | no | yes | Read a promo feature |
| `promo.list` | read | no | yes | List promo features |
| `script.compose` | remote | yes | yes | Compose a beat script from a brief with an LLM |
| `script.get` | read | no | yes | Read a clip script |
| `script.list` | read | no | yes | List clip scripts |
| `script.validate` | read | no | yes | Validate a clip script |

### edit (4)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `video.concat` | exec | no | yes | Assemble clips into one video (edit list) |
| `video.grade` | exec | no | yes | Colour-grade a video or image with a preset |
| `video.speed` | exec | no | yes | Speed up or slow down a video (optionally keeping its audio in sync) |
| `video.trim` | exec | no | yes | Trim a video to a start/end time |

### hooks (5)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `hooks.add` | write | no | yes | Add a hook format of your own |
| `hooks.fill` | read | no | yes | Fill a hook format into a hook line |
| `hooks.formats` | read | no | yes | List the built-in viral hook formats |
| `hooks.recommend` | read | no | yes | Recommend hook formats for what you are working on |
| `hooks.remove` | write | no | yes | Remove a hook format of your own |

### image (18)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `image.adjust` | exec | no | yes | Adjust an image's brightness, contrast, saturation, gamma, hue, sharpen or blur |
| `image.angles` | remote | yes | yes | Generate a character from multiple angles |
| `image.channel_mixer` | exec | no | yes | Mix the red, green and blue channels (channel mixer) |
| `image.crop` | exec | no | yes | Crop an image to pixels or an aspect ratio |
| `image.curves` | exec | no | yes | Apply a tone curve (master and per-channel) or a curves preset |
| `image.denoise` | exec | no | yes | Reduce noise in an image or video |
| `image.edit` | remote | yes | yes | Edit an image with an instruction |
| `image.effects` | remote | yes | yes | Apply a style effect to an image |
| `image.face_swap` | remote | yes | yes | Swap a face onto a target image |
| `image.models` | read | no | yes | List image models |
| `image.perspective` | exec | no | yes | Correct perspective (keystone) by insetting the four corners |
| `image.pixelate` | exec | no | yes | Pixelate an image or video |
| `image.remove_bg` | remote | yes | yes | Remove an image's background |
| `image.resize` | exec | no | yes | Resize an image |
| `image.transform` | exec | no | yes | Rotate or flip an image |
| `image.upscale` | remote | yes | yes | Upscale an image |
| `image.white_balance` | exec | no | yes | Shift an image's white balance (temperature and tint) |
| `video.overlay` | exec | no | yes | Overlay an image or logo on a video or image (watermark) |

### mcp (8)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `mcp.add` | write | no | human only | Add or update an MCP server |
| `mcp.call` | remote | yes | yes | Call a tool on an MCP server |
| `mcp.call_trusted` | exec | no | yes | Call a tool on a trusted MCP server |
| `mcp.enable` | write | no | human only | Enable or disable an MCP server |
| `mcp.list` | read | no | yes | List configured MCP servers |
| `mcp.remove` | destructive | yes | human only | Remove an MCP server |
| `mcp.test` | remote | yes | yes | Test an MCP server |
| `mcp.trust` | write | no | human only | Set a server's trust level |

### media (7)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `media.image` | remote | yes | yes | Generate an image |
| `media.job` | exec | no | yes | Poll a video job |
| `media.models` | read | no | yes | List video models |
| `media.speech` | remote | yes | yes | Generate speech |
| `media.text` | remote | yes | yes | Write text with an LLM |
| `media.video` | remote | yes | yes | Submit a video generation job |
| `video.probe` | read | no | yes | Probe a media file |

### persona (4)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `persona.delete` | destructive | yes | yes | Delete a persona |
| `persona.get` | read | no | yes | Read a persona |
| `persona.list` | read | no | yes | List personas |
| `persona.set` | write | no | yes | Create or update a persona |

### production (4)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `production.plan` | remote | yes | yes | Director: plan a production and assign the team |
| `production.produce` | remote | yes | yes | Director: produce and render a whole production |
| `production.prompt` | read | no | yes | Build a six-part phone-video prompt |
| `production.team` | read | no | yes | Show the production team roster |

### project (10)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `episode.add` | write | no | yes | Add an episode to a project |
| `episode.list` | read | no | yes | List a project's episodes |
| `project.create` | write | no | yes | Create a project |
| `project.delete` | destructive | yes | yes | Delete a project |
| `project.get` | read | no | yes | Read a project with its episodes |
| `project.list` | read | no | yes | List projects |
| `project.update` | write | no | yes | Update a project |
| `scene.add` | write | no | yes | Add a scene to an episode |
| `scene.list` | read | no | yes | List the scenes of an episode |
| `shot.add` | write | no | yes | Add a shot to a scene |

### provider (3)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `provider.configure` | write | no | human only | Assign a model to a role (human only) |
| `provider.status` | read | no | yes | Show providers and model assignments |
| `provider.test` | exec | no | yes | Ping the providers' model catalogues |

### render (1)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `render.reel` | exec | no | yes | Assemble a reel into one .mp4 |

### series (4)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `episode.produce` | remote | yes | yes | Produce one episode into a video |
| `episode.render` | exec | no | yes | Render an episode from its shots |
| `series.plan` | remote | yes | yes | Plan a series or microdrama |
| `series.produce` | remote | yes | yes | Produce a whole series start to finish |

### skills (3)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `skills.get` | read | no | yes | Read one skill's instructions |
| `skills.list` | read | no | yes | List the built-in and user skills |
| `skills.search` | read | no | yes | Search skills |

### social (1)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `social.status` | read | no | yes | Show which platforms are configured for publishing |

### studio (3)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `studio.hooks` | remote | yes | yes | Produce hook variants (Hook Multiplier) |
| `studio.publish` | remote | yes | human only | Publish a reel to a platform (requires an idempotency key; the AI-generated label is written into the caption) |
| `studio.reel` | remote | yes | yes | Produce a UGC reel (requires an idempotency key; a reel longer than 15 s is split into shots) |

### templates (3)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `template.add` | write | no | yes | Add a prompt template |
| `template.get` | read | no | yes | Get a prompt template |
| `template.list` | read | no | yes | List prompt templates |

### video (1)

| Capability | Tier | Approval | Agent | Summary |
| --- | --- | --- | --- | --- |
| `video.effects` | remote | yes | yes | Apply an effect to a video |

## Settings

Settings load in layers: defaults, then `TROUPE_HOME/settings.toml`, then the environment. Change model and provider settings from **Providers** in the app or with `provider.configure`.

| Setting | Default | Notes |
| --- | --- | --- |
| `openrouter_api_key` | none | `OPENROUTER_API_KEY` overrides. Set from the app or in `settings.toml` (owner-only). |
| `openrouter_origin` | `https://openrouter.ai` | `OPENROUTER_API_ORIGIN` overrides with `https://openrouter.ai`, `https://eu.openrouter.ai` or `https://us.openrouter.ai`. |
| `text_model` | `deepseek/deepseek-chat` | Scripts, hooks, captions, series plans. |
| `image_model` | `bytedance-seed/seedream-4.5` | `TROUPE_IMAGE_MODEL` overrides. |
| `video_model` | `bytedance/seedance-2.0` | `TROUPE_VIDEO_MODEL` overrides. |
| `speech_model` | `elevenlabs/eleven-v3` | Narration and voiceover. |
| `speech_voice` | `sarah` | A character's voice takes precedence when it is a real provider voice id. |
| `beatapi_base_url` | none | `BEATAPI_BASE_URL` overrides, then `providers.json` `talking_anchor.endpoint`. |
| `budget_cap_usd` | `10` | `TROUPE_BUDGET_CAP_USD` overrides. `0` disables the cap. |
| `approval_threshold_usd` | `0` | Per-action gate for any capability whose plan estimates at or above this. `0` disables it. |
| `output_dir` | none | Present in the table; not read in this release (media goes to `TROUPE_HOME/outputs`). |
| `use_ffmpeg` | `false` | Present in the table; not read in this release. |

## Environment variables

| Variable | For |
| --- | --- |
| `TROUPE_HOME` | The data directory (`~/.local/share/troupe` on Linux, `%LOCALAPPDATA%\troupe` on Windows). |
| `OPENROUTER_API_KEY` | The OpenRouter key. Overrides the key stored in settings. |
| `BEATAPI_API_KEY`, `BEATAPI_BASE_URL` | The BeatAPI key and optional base URL for talking-anchor clips. |
| `TROUPE_VIDEO_MODEL`, `TROUPE_IMAGE_MODEL`, `TROUPE_BUDGET_CAP_USD` | Overrides for those settings. |
| `TROUPE_PACKS_DIR` | The folder for character packs, scripts, assets and config (default `TROUPE_HOME`, seeded on first run). |
| `AGENT_BROWSER_BIN`, `AGENT_BROWSER_HOME`, `TROUPE_BROWSER_NO_SANDBOX`, `TROUPE_BROWSER_TIMEOUT_SECS` | The browser agent: the binary, the Chrome home, the sandbox flag, the per-command timeout (default 120 s). |
| `TIKTOK_ACCESS_TOKEN`, `YOUTUBE_ACCESS_TOKEN`, `IG_ACCESS_TOKEN`, `IG_USER_ID`, `IG_VIDEO_URL` | Publishing credentials. |

## Data

`TROUPE_HOME` holds `settings.toml`, `state.db`, `outputs/` (generated media, uploads under `outputs/uploads/`, clips under `outputs/clips/`), `characters/`, `content/`, `assets/`, `config/`, `templates/`, `hooks/`, `skills/`, `mcp/`, `beatapi.env` and `data/cost_log.csv`.

## Command line

```bash
troupe web                     # the app in a browser on all interfaces; prints the network address to open on a phone
troupe web --no-lan            # this computer only (127.0.0.1)
troupe app                     # the desktop window
troupe doctor                  # check this machine
troupe capabilities [--group]  # the list above
troupe describe <id>           # one capability's arguments and flags
troupe call <id> k=v ...       # run any capability (add --plan to preview, --yes to approve)
troupe approvals [pending]     # list approvals
troupe approvals approve <tok> # approve one
troupe ledger                  # spend and cap
troupe project|series|beat|pack|persona|hooks|formats|skills|render|publish|social|mcp|tui|balance ...
```
