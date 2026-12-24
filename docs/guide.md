# troupe guide

troupe is a local AI studio for short-form video: UGC ads and reels, recurring creator characters, scripted clips, and vertical microdramas. You describe what you want, the studio drafts a plan, and **nothing spends money until you approve it** — unless you have deliberately turned on an automation's go mode.

This guide follows the order you will actually work in: start the app, connect a provider, make a first image, build a character, produce a reel, script a series, then automate it. Every example can be typed as written.

```mermaid
flowchart LR
  A[Brief or prompt] --> B[Plan + estimate]
  B --> C{You approve}
  C -->|yes| D[Generate / edit]
  D --> E[Render + QA]
  E --> F[Download & share]
  E --> G[Publish / schedule]
  G --> H[Posts + analytics]
  C -->|no| I[Declined, recorded]
```

> [!TIP] New here? Do the first three sections only — start the app, add a key, make one image. Everything else is optional depth you can come back to.

## Start troupe

Install troupe from the [latest release](https://github.com/ianclemence/troupe/releases): a per-user installer on Windows, a drag-to-Applications disk image on macOS, or a `.deb` / tarball on Linux. Then start it one of two ways:

```bash
troupe web    # the app in your browser (recommended)
troupe app    # the same app in its own desktop window
```

`troupe web` prints the address to open — by default it is reachable from your phone or another device on the same network or tailnet. To keep it on this computer only:

```bash
troupe web --no-lan
```

The desktop window remembers its size, position, and page zoom between launches, and only one window runs at a time. Keyboard: `Cmd/Ctrl+Q` quits, `Cmd/Ctrl` + `+` / `-` / `0` zooms.

All of your work — characters, assets, projects, spend ledger — lives in one folder you can back up as a whole:

| Platform | Where troupe stores your work |
| --- | --- |
| Linux, macOS | `~/.local/share/troupe` |
| Windows | `%LOCALAPPDATA%\troupe` |
| Anywhere (override) | Set `TROUPE_HOME` before starting troupe |

Not sure everything is in place? Ask the doctor:

```bash
troupe doctor
```

It reports whether your provider key is set, whether `ffmpeg` (needed to render reels) and the browser tool are on your PATH, and the current model settings.

## Connect your provider

Nothing generates until a provider key exists. troupe talks to two, and the
order below is the order on the Providers page.

**BeatAPI** is the default for talking-character video. The mini studio uses
it for talking-anchor clips in **Scripts & clips** whenever a script calls
for one. Create a key at [beatapi.io](https://beatapi.io) under
**Dashboard → API Keys**, paste it into the BeatAPI card, and press
**Save key**. A new BeatAPI account starts on free credit; a top-up unlocks
the paid video models. If it is not connected, anchor beats fall back to
stills.

**OpenRouter** is the provider behind everything else — writing, images,
generated video, voice, and every creative tool — from one key:

1. Go to [openrouter.ai](https://openrouter.ai), sign in, and open **Settings → API Keys → Create key**.
2. In troupe, open **Providers** and paste the key into the OpenRouter card.
3. Press **Save key**. It is written to `settings.toml` in your troupe folder with owner-only permissions; the app only ever shows a masked hint afterwards.
4. Add credit under **Settings → Credits** on OpenRouter. A key with no credit fails every call.

Press **Test providers** after saving a key. troupe asks each provider for
its model list and reports the count. This costs nothing.

> [!NOTE] Keys stay on this computer. troupe never sends them anywhere
> except the provider they belong to, and they are never written into the
> database.

## Choose the model for each job

Below the provider cards, the **Which model does which work** table sets the default model for five jobs. Sensible first choices:

| Job | What it powers | Recommended first choice |
| --- | --- | --- |
| Text | Scripts, hooks, captions, series plans | `deepseek/deepseek-chat` |
| Image | Stills, edits, upscales, angles, effects | `bytedance-seed/seedream-4.5` |
| Video | Generated clips and talking anchors | `bytedance/seedance-2.0` |
| Speech | Voiceover and narration | `elevenlabs/eleven-v3` |
| Voice | Default voice id | `af_bella` |

Type a model slug or pick from the suggestions, then press **Save**. Defaults live in `settings.toml` and apply everywhere at once.

Each generation tool also has its own **Model** menu — that choice applies to that one run only and resets next time. Change the default in Providers to change every tool; change it inside a tool to experiment once.

### The spend cap

The **Limit in dollars** field is a hard cap on total spend across all providers. When the ledger reaches it, troupe refuses every further paid call *before* it can spend. Set it to `0` to remove the cap. Your running total is always visible in the sidebar (**Spend**) and in detail under Providers.

## Make your first image or video

Open **Home**. The composer is the fastest path to a single image or clip:

1. Choose **Video** or **Image** in the segmented control at the top of the composer.
2. Describe the scene. For example: `A close-up portrait of a young woman at golden hour, warm rim light, soft breeze moving her hair, 85mm lens`.
3. Leave the five setup chips (**References, Film setup, Camera, Color palette, Lighting**) on **Auto** unless you have a look in mind — Auto lets the model decide. On a phone these live behind the **Options** row, collapsed by default.
4. Set model, resolution, ratio, and length in the bottom row.
5. Press **Generate**.

The price estimate sits on the Generate button (for example `+ ~$0.50`). Pressing **Generate** opens the approval dialog: what will happen, step by step, with the estimated cost. Nothing is charged until you press **Approve & run**.

- **Images** appear in the dialog and in **Generations** moments later.
- **Video** is asynchronous: the job is submitted, the pill at the bottom right tracks it (`Review` appears there when something needs you), and you can start other work. When the clip finishes, a message tells you and it lands in **Generations**.

### References: `@` and attachments

- Type `@` in the prompt and pick a character — troupe attaches that character’s identity photos.
- Drag an image onto the composer or press the paperclip to attach up to six reference files. They are saved to **Assets** first, shown as thumbnails, and removed with the × on each thumbnail.

## Your Assets library

**Assets** is your shared shelf: every photo, clip, and voice file you upload once and reuse in any tool or project.

- **Add files** with **Upload** on the Assets page, or drop files anywhere on the page. Accepted: PNG, JPG, WebP, GIF, MP4, MOV, MP3, WAV.
- **Rename** by clicking a card’s name. **Tag** by typing in the `+ tag` box and pressing Enter; search finds tags, names, and kinds.
- **Delete** with the trash icon on a card (with confirmation). Uploaded files are yours to remove; generated files live in **Generations**.

Every image tool reads from Assets: press **Choose image** and pick a card, **Upload** to add one, or paste a public `https://` link for images hosted elsewhere.

## Characters

A character is a person the studio keeps consistent — the same face, voice, and tone in every image, clip, and episode. Open **Characters** to see all of them, your own elements and the shipped packs together.

troupe ships with two pack characters, **Margo** and **Dev**. A pack character is a folder in `characters/<id>/` with a `character.json` and reference photos; you edit its description and looks there. Pack characters can’t be deleted from the app.

### Make a new character

Press **New character** and fill in the form:

- [ ] **Name** and **Handle** — for example `Maya` and `@maya.makes`
- [ ] **Reference photos** — five to twenty clear photos of the same face: front, three-quarter left, three-quarter right, a smile, a profile. Upload them, pick them from Assets, or paste public links, one per line
- [ ] **Voice id** and **Tone** — a voice id the provider knows (for example `af_bella` or `alloy`) and a few words of tone, such as `warm, casual, friend-next-door`
- [ ] **Palette** — optional brand hex codes, for example `#1f6feb, #0a0f1a`

Press **Create character**. From then on:

- Type `@maya` in any Home prompt to bind her identity photos to that generation.
- Cast her from her card with **Cast in a reel**.
- Open her card to review photos and voice, or delete her (your own characters only).

> [!TIP] The **Identity refs** tool under Tools does the same job in one flow — name, photos, voice, tone, then **Train identity** — and creates the character for you.

## Make a UGC reel

The **UGC Reel** tool builds a complete short video from a brief: script, visual, voiceover, and caption.

1. Choose the **Character** who stars.
2. Type the **Product or topic** and a short **Brief** — for example product `Glow Ritual vitamin-C serum`, brief `30-something creator, skeptical about serums, won over by the glow`.
3. Pick **Platform** (TikTok, Reels, and Shorts are all vertical) and **Seconds**.
4. Pick **Video** for generated clips or **Image stills** for a slideshow.
5. Press **Produce reel** and approve the plan.

troupe writes the script, generates the visual, records the voiceover in the character’s voice, and drafts the caption. A single generated clip is at most 15 seconds, so a longer reel is made as **several shots** — each is generated and joined when you render, never silently shortened.

Press **Render reel** to join the assets into one vertical MP4. Then either:

- **Download** the clip and share it yourself — the caption, including its `#ai-generated` label when disclosure is on, is copied with it, or
- **Publish** it from the reel (see below).

### Publishing, honestly

Publishing is a separate step and always needs your approval. It only works when the platform’s environment variables are set (`TIKTOK_ACCESS_TOKEN`; `YOUTUBE_ACCESS_TOKEN`; `IG_ACCESS_TOKEN` + `IG_USER_ID` + a public `IG_VIDEO_URL` for Instagram), and the defaults are conservative:

| Platform | What troupe posts by default |
| --- | --- |
| TikTok | Visible only to you (`SELF_ONLY`) until you change it in the TikTok app |
| YouTube | Private until you change it in YouTube Studio |
| Instagram | Needs the clip at a public `https://` URL first |

Platforms are not sent a separate AI-disclosure flag, so with disclosure on (the default) the label `#ai-generated` is written into the caption text itself when the reel is produced. `studio.publish` and `studio.reel` require an idempotency key in API/CLI use, so a retried request can never post or spend twice.

### Marketing, ad variants, and faceless

- **Marketing** turns a product into a platform-ready UGC ad from a hook format: pick the hook, describe the product, press **Create ad reel**.
- **Ad variants** produces several complete reels for one product, each with a different opening hook — compare them and publish the winner.
- **Faceless** makes a narrated explainer with nobody on camera: topic in, narration script, stills, and a rendered reel out.

## Edit and restyle an image

Six tools work from an image you choose from Assets, upload, or link:

| Tool | What it does | Tip |
| --- | --- | --- |
| Edit image | Change anything by instruction, e.g. “Replace the background with a sunlit kitchen, keep the subject and lighting” | Be specific about what must *not* change |
| Upscale | Restore detail, enlarge to 2K or 4K | The model is asked for 4K output; results depend on it |
| Face swap | Put one face onto another photo, keeping pose, clothing, light, and background | Clean, well-lit faces read best |
| Angles | The same subject from several camera angles at once | Pick front, three-quarter, and profile for a reusable set |
| Effects | A named look: golden hour, film grain, anime, claymation, watercolor, vintage | — |
| Mixed media / Remove background | Collage/comic/pixel remixes, or a transparent cutout PNG | — |

These are edit-model prompts, not dedicated models — there is no brush, mask, layer stack, or video face swap. Describe the change in words.

**Audio** speaks text through the speech model. Music and sound effects are not wired; the tool refuses those kinds instead of pretending.

## Scripted clips and the mini studio

**Scripts & clips** renders a different kind of production: a beat script for one character, built beat by beat — a look, timed lines, on-screen text, and an optional promo moment.

- Press **Render preview** to build the whole clip from the character’s own photos with **no provider calls and no spend** — check timing, captions, and layout first.
- A **live render** generates stills/anchors and voice through providers and asks for approval first.
- Every render runs QA checks (duration, hook, claims, identity references). A clip that fails is saved as `qa_failed.mp4` and never enters your library as finished work.
- **Re-rendering the same clip does not re-spend.** The generated visuals and voice from the previous run are reused, so fixing a failed check costs nothing again — only genuinely new generation is charged.

Cost per clip is itemised in the result and in `data/cost_log.csv` under your troupe folder; `troupe beat cost` reads it back.

## Hooks

A hook is the first line of a short video — the difference between a skip and a watch. **Hook formats** ships ten built-in formats drawn from real high performers (POV, Before and After, Day N, Ranking by Tier…). Each card shows the fill-in template, real examples, the first visual beat, and the reach multiple observed in the source sample — a historical signal, not a prediction for your video.

- **Fill this template** turns blanks like `[your product]` into a spoken opening line.
- **Recommend a format**: describe what you’re making — `hair oil UGC for dry frizzy hair`, `booktok review of a mystery novel` — and troupe returns the three best-fitting formats with a line on why each was picked.
- **Add your own format** with a name, a `[bracketed]` template, an example, and tags. Yours are recommended, filled, and deletable like the built-ins.

## Microdramas and series

A **project** is a production — a campaign, a series, or a microdrama. Projects hold episodes, episodes hold scenes, and scenes hold shots.

### Start a project

Open **Projects → New project** and give it a title, a kind (UGC, Series, Microdrama, Campaign), and a brief. For example:

- Title: `The Midnight Bakery`
- Kind: `Microdrama`
- Brief: `A vertical microdrama about a baker who inherits a cursed recipe. Warm, cosy, a little eerie.`

### Always know what’s next

The top of a project always offers the next move:

| Project state | What troupe offers |
| --- | --- |
| No episodes yet | **Plan the series** — the writing model turns the brief into episodes, scenes, and shots |
| An episode is planned | **Produce & render** — shots and dialogue voiceover are generated, then joined into one vertical video |
| An episode is produced | **Render episode** — assemble the finished episode |
| Every episode rendered | **Plan next episode** — the story continues |

A progress bar counts rendered episodes; **Produce all** runs every unrendered episode in one go, and each episode also has its own **Produce episode** button. Rename from the project header; **Delete** removes the project’s structure (your generated files stay in Generations and Assets) and always asks first.

## Automation

Automation keeps a project moving on a schedule — the director checks what the project needs next and either queues a plan for your approval or, in go mode, produces it within strict limits. Publishing is never automatic in either mode. The full rules live in [Automation](automation.md).

Turn it on inside a project under **Automation**:

- [ ] **Schedule** — written the way you say it: `every 6h`, `daily 09:00`, `weekdays 09:00`, `mon,wed,fri 18:00`
- [ ] **When it runs** — **Stop at a plan for my approval** (plan-first, the default) or **Director goes ahead within limits** (go mode)
- [ ] **Max runs per day** — default 3
- [ ] **Budget** — required for go mode; a cap on this automation’s own spend
- [ ] **Visuals** — video clips or image stills
- [ ] **Pause after failures** — default 2 consecutive failures

| Mode | Behaviour |
| --- | --- |
| Plan-first | Each run ends in `waiting_for_approval`. If a plan is still unapproved when the next run is due, it is **replaced** (`superseded`) — approvals never pile up. |
| Go | Produces immediately within limits. Requires a positive budget, and one automation can spend at most **the smaller of its budget and $2.00 per UTC day** of its own runs. |

Limits that always apply (unless you run a manual tick with `respect_limits: false`):

| Limit | Rule |
| --- | --- |
| One at a time | No new run while the previous automation run is still going |
| Daily runs | At most `max_runs_per_day`, counting only this automation’s own runs |
| Budget | Estimate + spend must fit the automation budget (its own runs) and the settings cap (all spend) |
| Failures | At `max_failures` in a row the automation pauses itself that same tick and marks the run failed with the reason |

> [!WARNING] Go mode spends real money with nobody in the loop. The required budget plus the $2/day ceiling are the guardrails — set the budget to what a wasted day would cost you, not what a good day earns.

## Approvals and background work

Paid and destructive actions never run on an agent’s say-so. When one is queued, the pill at the bottom right shows what is waiting and offers **Review**; the same list is under the **Approvals** button at the top right.

The approval dialog shows the exact plan — steps in order and the estimated cost — before anything runs. **Approve & run** replays precisely that request; **Cancel** declines it and records the refusal. There is no undo for a spent generation, which is why the estimate is always on the button and in the dialog.

Background work queues, meanwhile: submit a video, start a reel, open another tool — the pill tracks progress on every screen and clears itself when the work lands in **Generations**. An approval token is single-use; an agent can request work but can never approve its own.

## Generations and Favorites

**Generations** collects every image, video, audio clip, render, and upload you have made. Filter by kind with the pills at the top, search by prompt or model, and switch between grid and list layouts. Press a card to open it: play the video, read or copy the prompt, open the file, download it, or star it.

**Favorites** is the starred subset — star what you reuse and find it in one place.

## Bring other tools to an agent

troupe is built to be driven by an AI agent, with the same approval rules as for a person:

```bash
troupe mcp    # serve every troupe capability over MCP (stdio)
```

An agent sees each capability’s plan, and paid or destructive calls still wait for your approval token. You can also connect troupe to *other* MCP servers: add one, test it, then set its trust level yourself:

| Trust level | Meaning |
| --- | --- |
| `ask` | Every call from that server needs a person’s approval |
| `allow` | Trusted path — an agent may call it directly |
| `deny` | Refused entirely |

The [MCP & agents](mcp.md) page covers the protocol details; [Skills](skills.md) covers installing reusable agent skills into a project.

## Command line quick reference

| Command | What it does |
| --- | --- |
| `troupe web` | Start the app in a browser (LAN-reachable by default; `--no-lan` for loopback) |
| `troupe app` | Open the desktop window |
| `troupe doctor` | Check keys, ffmpeg, browser tool, and settings |
| `troupe capabilities` | List every capability the registry exposes |
| `troupe describe <id>` | Show one capability’s arguments and tier |
| `troupe call <id> key=value` | Run any capability directly (`--yes` approves as the person at the terminal) |
| `troupe approvals pending` | List waiting approvals |
| `troupe approvals approve <token>` | Approve one |
| `troupe ledger` | See recorded spend |

Every setting, environment variable, and capability is in the [Reference](reference.md).

## Cost, kept honest

Every paid call shows its estimate before it runs and records the provider’s actual charge when reported. The sidebar **Spend** figure and the Providers ledger are a running tally from those records — your provider account has the final numbers.

An example month, by job (illustrative — your numbers will differ):

```chart
{"title": "Example month by job (USD)", "unit": "$", "labels": ["Text", "Images", "Video", "Speech"], "values": [2, 18, 42, 6], "caption": "Video dominates when every reel is generated; previews and image mode are where the savings hide."}
```

Ways to keep spend low, in order of impact:

1. Keep the text model on a cheap, capable model such as `deepseek/deepseek-chat`.
2. Preview scripted clips before any live render (previews spend nothing).
3. Use image mode when a clip isn’t needed, and check the estimate on the approval dialog before approving.
4. Give automations small budgets — go mode stops at the smaller of its budget and $2/day automatically.

## Troubleshooting

**`troupe doctor` says the key is missing.** Add it in **Providers** and press **Test providers**. If calls still fail, check credit on the provider’s own settings page — a key with no credit fails every call.

**Rendering says ffmpeg is missing.** Install ffmpeg and make sure it is on your PATH, then restart troupe. Nothing renders without it; generation itself does not need it.

**An approval seems stuck.** Open **Approvals** (top right) or the pill’s **Review**. In plan-first automation, a stale plan is replaced by the next run — if yours was superseded, approve the newest token instead.

**A video job is still running.** The run is left `video_pending` with its job id in the error. Poll it with `media.job` using that id; when it completes, the clip is already in Generations and the run can be rendered.

**QA failed (`qa_failed.mp4`).** Read `qa.json` next to the clip, fix the named checks (claims wording, duration, missing identity references), and render the same clip again — the previous run’s generated visuals and voice are reused, so the re-render does not pay for them twice.

**The app is unreachable from your phone.** `troupe web` binds all interfaces by default and prints the address; use that exact address (including the port) from a device on the same network or tailnet. Restart with `troupe web --no-lan` only if you want this computer alone to reach it.

## Where to go next

- [Automation](automation.md) — schedules, modes, limits, and failure behaviour in full
- [Social accounts & publishing](social.md) — connecting accounts, posting, scheduling, and analytics
- [Mini studio](mini-studio.md) — character packs, beat scripts, routing, and QA
- [Projects & series](projects.md) — episodes, scenes, shots, and production
- [Hooks](hooks.md) — formats, recommendations, and reach data
- [Reference](reference.md) — every capability, setting, and environment variable
- [Architecture](architecture.md) — how the registry, approvals, and budget enforcement work underneath
