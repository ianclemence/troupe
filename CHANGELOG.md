# Changelog

## [0.1.10] - 2026-12-28

### Fixed

- **Windows taskbar icon:** Use the troupe camera mark for the running desktop window.
  The window now lets Windows load both window icon slots from the executable's
  icon set, so Windows can pick the proper size for the display instead of using
  an old, flat disc placeholder.

## [0.1.9] - 2026-12-28

### Fixed

- **Web layout on phones and narrow windows:** The sidebar no longer forces the page
  to render at its desktop width. Forms, cards, and project dialogs keep their text
  and controls inside the screen. Long pages scroll vertically, and the menus stay
  anchored to the controls you open them from.
- **Guide reader:** Keep the contents menu usable on a phone and restore focus when
  it closes. Render the guide's links, numbered steps, and code examples correctly.
  The old reader repeated the guide link in each page menu and dropped some code
  formatting.

### Changed

- **Guide:** Rewrite the main guide in plain language. Explain providers, assets,
  characters, credits, approvals, and publishing before the steps that use them.
  Show the current controls and clarify what costs money. Windows installer and
  desktop-app guidance are easier to follow.

## [0.1.8] - 2026-12-28

### Changed

- **Social accounts:** Separate the account label and token fields across TikTok,
  YouTube and Instagram. Show each platform's published mark. Remove Bluesky from
  account setup, publishing, scheduling, credentials and documentation. Existing
  account credentials and post records remain on disk but no longer appear in the app.
- **Phone navigation:** Keep the current page title visible, make the active section
  easy to find in More, and keep the Tools sheet reopenable. Return focus to the
  page when the menu closes.
- **Forms and dialogs:** Reconnect field labels, widen inputs in two-column forms,
  and keep tall textareas on their own row. Preserve character details while editing
  and check name conflicts before saving. Use clear save wording for reference photos.

### Fixed

- **Media cards:** Removing an item from Favorites no longer replaces the gallery
  with its empty state. Actions work in filtered galleries, and the details view
  returns to the card it came from. Home thumbnails keep their aspect ratio and hide
  prompts on touch screens.
- **Assets and studio results:** Keep the illustrated Publish and Open generation
  actions on rendered reels and ad variants. Publishing from the overflow menu uses
  the chosen platform. Ad options read correctly and the picker uses the selected tab.

## [0.1.7] - 2026-12-28

Home and navigation redesign for the web and desktop apps.

### Changed

- **Home:** Lead with a new scene composer and clear buttons for starting a reel or
  a project. The four example ideas now show the output type and length they load.
  The workspace heading, duplicate safety message, and empty recent section are gone.
  Recent generations appear when there is work to show.
- **Navigation:** Tighten the desktop sidebar and group the device and Guide links.
  Providers and Spend follow, while expanded Tools scroll inside the sidebar without
  covering the footer. The Create entry opens the home composer.
- **Mobile:** Keep prompt, model, Generate, and image settings usable down to 320px.
  Choose one, two, four, or six images in image mode, with the count shown in the
  button and included in the generation request.

## [0.1.6] - 2026-12-24

Cards, menus, and the mobile guide, a craft pass modelled on shadcn/ui and the Laravel docs.

### Added

- **Dropdown actions everywhere (shadcn-style).** Media cards, the asset viewer,
  character cards, the project header, and reel results now show one primary action
  plus a single "â€¢â€¢â€¢" overflow menu (Favorite, Publish, Share, Download, Copy prompt,
  Open, Deleteâ€¦) instead of a pile of buttons. Menus open from their trigger
  (180ms ease-out), close on outside click / Esc / scroll, support arrow-key
  navigation with focus return to the trigger, and check-mark the Favorites toggle.
- **Mobile guide drawer.** On phones and tablets the docs navigation becomes a
  Laravel-style slide-over: hamburger in the header, "On this page" first, then the
  grouped docs tree; backdrop, Esc, and link tap all dismiss it. Diagrams scroll
  horizontally instead of shrinking. Verified at 320 / 390 / 600 / 820 / 1024 /
  1280 / 1440px with zero horizontal overflow.

### Changed

- **Media cards are clean on every screen.** Generations cards (Home and
  Generations) show no filename, prompt, or metadata by default on touch devices.
  The details reveal on hover or keyboard focus only, exactly like desktop. Hover
  effects are gated to devices that can actually hover, so nothing sticks after a tap.
- **One primary action, everywhere.** The same overflow pattern now covers the
  character modal (Cast plus Edit/Delete in the menu), ad-variant results, automation
  rows, provider cards (Create a key stays visible, the rest move to the menu), reel
  results, and Assets cards. Icon-only targets meet the 44px coarse-pointer minimum.
- **Guide header and diagrams.** The page title next to the docs logo is gone. Mermaid
  diagrams render in a neutral zinc theme with Inter labels on every page that uses
  them, and scroll sideways on phones instead of shrinking.
- **No blue, anywhere.** A sweep removed the last navy and blue remnants: top bar,
  tasks pill, tab bar, select chevron, guide theme color and callouts, and the desktop
  app icon (now a zinc square with a grey disc). Dead CSS and JS from earlier layout
  passes were deleted in the same sweep.
- **Plain copy sweep.** All docs, README, changelog, and app strings now follow one
  writing standard: short everyday words, active voice, no em dashes, no filler.
  Built-in skills and samples are documented as troupe's own.
- **Skills, localized.** Project skills in `.opencode/skills/` now start with troupe
  rules that map each skill to this codebase (zinc tokens, `openActionMenu`, the
  two web files, screenshot verification). `AGENTS.md` records the process: pstack
  model roles, the five design skills, and the hard rules above.
- **Guide logo centred.** The docs header logo sat 13.5px high (a leftover sidebar
  margin on the header brand); it is now vertically centred in the header at every
  size. Sidebar group labels ("Getting started", "Publishing"â€¦) are small dim
  uppercase headings, visually distinct from the brighter links beneath them.

## [0.1.5] - 2026-12-24

Guide and studio polish round, from screenshot review.

### Added

- **Laravel-style documentation layout.** Three columns: grouped docs tree on the left,
  content centre, sticky "On this page" rail on the right; slim docs header with version
  pill; mobile contents menu. Flat `.md` files per page, served at `/guide/<name>`,
  the same convention as the Laravel docs source.
- **Mermaid and charts in docs.** Fenced `mermaid` blocks render as themed diagrams
  (self-hosted, loaded only on pages that use them), and fenced `chart` JSON blocks render
  as bar charts. Diagrams added to the guide pipeline, automation flow, and the
  architecture wiring overview; an example spend chart in the guide's Cost section.
- **Social accounts page.** Account management moves out of Providers to its own page
  (sidebar + phone More), with a pointer card left in Providers. New
  [Social accounts & publishing](social.md) doc page covering connecting, publishing,
  scheduling, the Posts manager, and analytics.

### Changed

- **BeatAPI is the default provider.** It is listed first everywhere (Providers page,
  provider status), the talking-anchor router falls back to BeatAPI when no config
  overrides it, and the guide's provider section leads with it. OpenRouter still powers
  text, image, speech, and generated video.
- **Character sheet form fixed.** The reference-image field was squeezed into a
  half-row column and its buttons spilled outside the card on desktop; fields are now
  Tier|Aspect, Resolution|Model, then a full-width reference row.
- **Composer focus border removed.** The textarea no longer gets a square white focus
  rectangle and the composer border no longer changes on focus.

## [0.1.4] - 2026-12-24

Last-mile hardening from live verification against real platform data.

### Fixed

- Bluesky stats read the exact `likeCount` from `getPostThread` (the paginated
  `getLikes` page undercounts popular posts at 50).
- Connecting a 17th account on one platform is now refused with a clear error
  instead of silently writing a slot that is never read back (limit: 16 per
  platform, 64 across the four supported platforms).

### Added

- Verified end-to-end against live Bluesky data: a real posted row refreshes to
  its exact like count through Refresh stats.

## [0.1.3] - 2026-12-24

More of the last mile: a fourth platform, retrying failed posts, and view/like counts.

### Added

- **Bluesky publishing.** Connect with handle + app password in Providers; posts go out via
  AT Protocol (session, blob upload, video embed) with the usual visibility/approval flow.
- **Retry failed posts.** Failed rows in Posts get a Retry action (`social.retry_post`,
  approval-gated, idempotency-key required) that re-runs the post immediately.
- **Post stats.** `social.stats` refreshes YouTube view/like counts into the post record;
  the Posts view shows them (and a Refresh stats button). Other platforms show stored
  counts when a source provides them.
- **Carousel posts.** `social.post` accepts `files[]`: Instagram carousels (child
  containers) and Bluesky image posts (up to 4); other platforms fail cleanly with a reason.
  The Publish dialog can add images to build one.
- **Bulk scheduling.** Select multiple generations and schedule them in one approval
  (`social.schedule_batch`), spaced by a chosen interval; the tick publishes each when due.
- **Richer analytics.** Stats now also cover TikTok (video:list counts), Instagram
  (insights reach/likes), and Bluesky (likes), stored on the post record.

### Fixed

- Existing databases now migrate to schema v6 (stats columns), the v5 bump ensures the
  migration actually runs on 0.1.x databases instead of being skipped by the version gate.

## [0.1.2] - 2026-12-24

The last mile: connected accounts, posting, scheduling, and a content manager. Post Bridge-style
distribution built into troupe, on top of the creation studio.

### Added

- **Connected social accounts.** Connect TikTok, YouTube, and Instagram in Providers (paste a
  token once; stored in an owner-only `social.env` in your troupe folder, only ever shown
  masked). Multiple accounts per platform, each labelled; environment tokens still work.
- **Publish dialog.** From any reel or asset: pick accounts, set visibility per post (public
  by default, no more hardcoded private/self-only), edit the caption, post now or schedule.
  One approval covers the batch. `studio.publish` gains the same visibility choice.
- **Scheduling.** `social.post` with `schedule_at` queues posts; the server tick publishes
  them when due (30s cadence, same loop as automations). Cancel from the Posts view.
- **Posts content manager.** Sidebar + phone More entry: Upcoming (with Cancel), Published
  (with post links), and Failed (with the reason), all backed by a `scheduled_posts` table.
- **Post tracking.** TikTok posts check creator-info for allowed privacy levels and poll
  publish status for the public post URL; YouTube returns its watch URL; every attempt is
  recorded as a publication asset with visibility and account.
- **Share** in the asset view: OS share sheet with the file attached where supported,
  caption copied as fallback (token-bearing media URLs are never shared).

### Fixed

- Approved retries of idempotency-key capabilities (studio.reel, studio.publish, social.post)
  failed after approval because the replay dropped the key. Approvals now store the key
  (schema v5 migration) and replay with it; a regression test covers the flow.
- Windows checkout was blocked by committed test artifacts under a `C:/` path; removed and
  gitignored. macOS build used a non-existent modifier flag; fixed to `SUPER`.

## [0.1.1] - 2026-12-24

The guide, rebuilt: a proper documentation reader and a rewritten, task-oriented guide.

### Added

- **Documentation reader.** Every doc page now renders with a sticky table of contents with
  scroll-spy, reading-progress bar, heading anchors, rich markdown (bold/italic/code, nested
  and checklist lists, tables, callouts for notes/tips/warnings, fenced code blocks with
  language labels and copy buttons, images), and a mobile contents menu, in the app's own
  dark visual system.
- **Rewritten guide.** Reorganized around the work in order, start, connect a provider,
  models and the spend cap, first generation, assets, characters, reels (including
  shot-splitting and honest publishing defaults), edit tools, scripted clips and QA
  re-renders, hooks, microdramas, automation (go-mode budget and daily ceiling, superseded
  plans, failure pause), approvals, agents, a CLI table, costs, and troubleshooting.

### Fixed

- Guide rendering previously dropped bold markers, code spans that crossed line breaks inside
  list items, and overflowed on wide code blocks and tables; all ten doc pages now sweep
  clean at desktop and phone widths.

## [0.1.0] - 2026-12-22

The first release of troupe: an AI production studio in Rust, behind one approved capability
registry.

### Highlights

- **One registry, five views.** Every action is declared once as a capability (id, group,
  JSON-Schema arguments, permission tier, side-effect class, dry-run support, handlers). The
  CLI, the loopback web app, the native desktop window, the terminal dashboard and the MCP
  server all dispatch through `Registry::dispatch`. The registry holds 108 capabilities in
  eighteen domains.
- **Enforced approvals.** `Remote` and `Destructive` operations are refused without a human's
  decision; the dispatcher queues a plan and a single-use token, and approving replays the
  stored invocation. An agent cannot approve its own operation. `studio.publish`, `mcp.add`,
  `mcp.remove`, `mcp.enable` and `mcp.trust` are human-only even with an approval presented.
  Every attempt at a known capability, refused or not (and every idempotent replay), is
  audited.
- **A budget you can see.** Each call's estimate is checked against `budget_cap_usd` (default
  $10, or `TROUPE_BUDGET_CAP_USD`) before it spends; the ledger records estimates and the
  provider's reported cost; `troupe ledger` shows both.
- **Media over OpenRouter.** `media.text`, `media.image`, `media.video` (an asynchronous job),
  `media.job` (poll and download, recording the actual cost), `media.speech` and
  `media.models`. One OpenRouter API key is the only credential generation needs.
- **Personas and the UGC reel studio.** A recurring AI influencer with identity reference
  images, a voice and a brand kit; `studio.reel` writes the script, generates a clip or stills,
  synthesises the voiceover, writes the caption and leaves the run `ready_for_review`.
- **The character-agnostic mini studio (`troupe-packs`).** Margo is character pack #1. A
  creator is a folder + `characters/<id>/character.json` + reference stills; a clip is a beat
  script naming a character, a look and a promo feature by id. `beat.generate` routes each beat
  (BeatAPI Muse Video 2 anchors, OpenRouter stills and speech, local product b-roll), assembles
  the MP4 with top-centre on-screen text, per-beat TTS and loudness normalisation, runs QA and
  writes a per-clip cost ledger. `--mode preview` does the whole timeline with the pack's own
  stills at no cost. Groups `cast` and `beats`.
- **Hook formats and the Hook Multiplier.** Ten built-in fill-in hook formats with examples,
  first beats and observed reach benchmarks (`hooks.formats`, `hooks.fill`, `troupe formats`),
  and `studio.hooks`, which produces one full reel per hook and ranks the variants.
- **Creative tools.** `image.edit`, `image.remove_bg`, `image.upscale`, `image.angles`,
  `image.face_swap`, `image.effects`, `video.effects` and `audio.generate`. OpenRouter calls
  with the source image as an input reference, honestly documented as prompts rather than
  dedicated models.
- **Projects, series and microdramas.** `project.create` / `get` / `list` / `update` /
  `delete`, `episode.add` / `list`, `scene.add` / `list`, `shot.add`, and the pipeline
  `series.plan` â†’ `episode.produce` / `series.produce`, then `episode.render`: polls shot jobs,
  joins the shots into one vertical `.mp4` and muxes the episode's dialogue voiceover.
- **Editing and finishing tools (`troupe-edit`).** Pure-Rust captions (`captions.*`), grade
  presets, trim/concat/probe/speed, image adjust/crop/resize/transform, and the finishing set:
  tone curves, white balance, denoise, pixelate, perspective, channel mixer, watermark overlay,
  two-pass audio loudness normalisation, audio mix, ducking and tempo. Deterministic ffmpeg
  calls, no credits.
- **Render with ffmpeg.** `render.reel` (`troupe render <run>`) turns a run's clip or stills,
  voiceover and caption into one vertical `.mp4`, running ffmpeg from an argument vector, never
  a shell.
- **Human publishing.** `studio.publish` (`troupe publish --run <run>`) posts a rendered reel
  to TikTok, YouTube Shorts or Instagram Reels when the platform credentials are in the
  environment, and records honestly when a platform is not configured. `social.status` says
  which are configured. AI-generated content must be disclosed (`ai_disclosed`, default true).
- **Skills.** `skills.list`, `skills.get` and `skills.search`, with twelve built-in `SKILL.md`
  skills compiled into the binary and user skills under `TROUPE_HOME/skills/<name>/SKILL.md`.
- **A built-in browser agent.** Nineteen `browser.*` capabilities over the `agent-browser` CLI
  and a private Chrome: open, navigate, back, forward, reload, snapshot, click, type, key,
  scroll, hover, screenshot, text, console, status, close, evaluate, viewport and tabs, with
  re-snapshot discipline and untrusted-page rules.
- **MCP both ways.** `troupe mcp` serves the registry with five discovery tools that never
  grow (`troupe_groups`, `troupe_capabilities`, `troupe_describe`, `troupe_invoke`,
  `troupe_doctor`) and always acts as an agent; the `mcp.*` client connects troupe to external
  MCP servers with per-server trust (`ask`, `allow`, `deny`), human-only configuration and
  secrets kept in a separate file.
- **Surfaces.** `troupe` (23 subcommands), `troupe web` (loopback, bearer token, host
  allow-list, origin check, no CORS), `troupe-app` (native window over the same server),
  `troupe tui` (ratatui dashboard with an approval confirm), `troupe mcp`.

### Known limits

- Video generation is asynchronous: `studio.reel` and the series pipeline return job ids and
  `media.job` downloads the clip. `episode.produce` does not render an episode itself;
  `episode.render` does. The mini studio's `beat.generate` polls its own jobs up to
  `wait_seconds`.
- BeatAPI Muse Video 2 anchors need `BEATAPI_API_KEY`; without it the router's
  `talking_anchor.provider` can be set to `openrouter`.
- The shipped character reference stills, book covers and product loops are labelled
  placeholders: replace them with real photos and recordings for identity-locked output.
- Face swap, upscale, angles, effects and background removal are prompt-driven edit-model
  calls, not dedicated models.
- A persona or character pack is reference images and prompt blocks, not a trained identity.
- `output_dir` and `use_ffmpeg` in `settings.toml` are not yet read (media always goes to
  `TROUPE_HOME/outputs`; rendering always uses ffmpeg when called).
- The built-in skills are plain text. No external account or server is contacted.

### Upgrading

None, this is the first release. `state.db` is created or migrated to schema version 3 when
it is opened.
