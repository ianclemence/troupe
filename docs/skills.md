# Skills

A skill is an instruction document for an agent (or a person) that says what to do for a job
and which troupe capabilities to call. troupe ships eighteen built-in skills and reads your own
from `<TROUPE_HOME>/skills/<name>/SKILL.md`. Skills are documentation: reading one never runs
anything and never spends. Every capability a skill names is still dispatched through the
registry, with its tier, approval and audit unchanged.

## The SKILL.md format

A skill is a Markdown file with a small YAML frontmatter between `---` lines, followed by the
body:

```markdown
---
name: ugc-reel
description: >-
  Produce a short-form UGC video for a persona. Use when: "make a
  UGC video", "product review", "unboxing".
argument-hint: "[persona] [product] [brief]"
allowed-tools: troupe
---

# UGC reel

## Capabilities

- `studio.reel`, runs the whole pipeline and returns the script, visual, voiceover,
  caption and a `run_id`.
- `render.reel`, turns the run's assets into one vertical `.mp4`.

## Workflow

1. Confirm the persona with `persona.get` …
2. Submit the reel with `studio.reel` …
```

| Frontmatter key | Required | Meaning |
| --- | --- | --- |
| `name` | **yes** | The skill's id. A file without a `name` is refused with `skill frontmatter needs a name`. |
| `description` | no | One or two sentences on what the skill does and when to use it; shown in listings and searched. |
| `argument-hint` | no | A hint for the arguments a caller would pass, e.g. `[persona] [product] [brief]`. |

`allowed-tools: troupe` appears in the files written for agent harnesses that understand the
convention; the parser ignores any key other than `name`, `description` and `argument-hint`. A
file under a user's skills directory that has no frontmatter gets an empty name and is skipped;
a built-in without a `name` would fail the skill test.

The body names capabilities by id in backticks and lays out a workflow: read the skill with
`skills.get`, describe each capability with `troupe_describe` (or `troupe describe <id>`), then
invoke it. The skills that were written for agents refer to the MCP tools (`troupe_describe`,
`troupe_invoke`); from the CLI the same calls are `troupe describe <id>` and `troupe call <id>`, and
from the web API `POST /api/invoke`.

## Built-in skills

All eighteen are compiled into the binary from `crates/troupe-skills/skills/<name>/SKILL.md`
(`include_str!`), so they cannot be missing at runtime and need no files on disk.

| Skill | What it is for |
| --- | --- |
| `ugc-reel` | Produce a short-form UGC video for a persona (review, try-on, unboxing, how-to): `studio.reel`, `render.reel`, hand-off to `studio.publish`. |
| `identity` | Set up a persona's identity, the "Soul ID" step: `persona.set` with `identity.reference_images`, a voice and a brand kit, attached by `media.image` / `media.video`. |
| `hook-variants` | The Hook Multiplier: `studio.hooks` with explicit `hooks` or a `count`, rank the variants, render the winner. |
| `publish` | Publish a finished reel or record a publication: `studio.publish` is human-only; check `social.status` first; disclose AI content. |
| `generate` | Media generation with `media.models`, `media.image`, `media.video`, `media.job`, `media.speech`, `media.text`, with model defaults and prompt craft. |
| `product-photoshoot` | Brand-quality product images in ten modes (studio shot, lifestyle, hero banner, Pinterest pin, ad creative, try-on, restyle, …) from a product reference. |
| `faceless-video` | A narrated explainer or story with no presenter: script, narration, one visual per beat, captions, render. |
| `browser` | Drive the built-in browser agent: `browser.open`, `snapshot`, `click`, `type`, `screenshot`, `text`, `close`, and the rules for page content. |
| `brandkit` | A visual brand system, palette, logo marks, typography, tone, saved to the persona's `brand_kit`. |
| `youtube-thumbnail` | A truthful YouTube thumbnail or vertical cover with a 3–5 word cover line, in 16:9, 9:16 or 4:5. |
| `marketplace-cards` | Marketplace listing images: a compliant white-background main image, secondary images and A+ copy. |
| `prompt-guide` | House rules for image, video and speech prompts: structure, camera moves, reference use, words-per-second figures. |
| `production-team` | The director and specialists: `production.team`, `production.plan`, `production.produce`, `production.prompt`; who spends and the budget stop. |
| `microdrama` | A vertical microdrama from a brief: `series.plan`, `episode.produce`, `episode.render`, `production.produce`. |
| `mini-studio` | Scripted clips from a character pack: `cast.*`, `script.*`, `beat.plan`, `beat.generate`, `provider.configure`. |
| `edit-tools` | Local ffmpeg finishing: `video.*`, `captions.*`, `audio.*`, `image.adjust`, `image.crop` and the rest. |
| `mcp-client` | External MCP servers: `mcp.list`, `mcp.test`, `mcp.call`, `mcp.call_trusted`; the trust levels. |
| `templates` | Prompt templates: `template.list`, `template.get`, `template.add`, and the six-part prompt. |

List them with `troupe skills`; read one with `troupe skills <name>` (or `--json`):

```bash
troupe skills
# ugc-reel               builtin  Produce a short-form UGC video for a persona (creator-style product revie
# identity               builtin  Set up a persona's identity - the "Soul ID" step. Train a recurring AI
# …

troupe skills prompt-guide
troupe call skills.get name=hook-variants
troupe --json call skills.search query=thumbnail
```

## User skills

Put a skill at `<TROUPE_HOME>/skills/<name>/SKILL.md`. Each top-level folder of the skills
directory is a candidate; the file's frontmatter `name` is what identifies it, and a user
skill with the same name as a built-in **shadows** the built-in. A folder without a readable
`SKILL.md`, or a file that does not parse, is skipped; other skills still load.

```text
%LOCALAPPDATA%\troupe\skills\
  my-show\
    SKILL.md        # frontmatter name: my-show
```

```bash
# Windows PowerShell
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\troupe\skills\my-show" | Out-Null
Copy-Item .\my-show-SKILL.md "$env:LOCALAPPDATA\troupe\skills\my-show\SKILL.md"
troupe skills            # my-show   user   ...
troupe skills my-show
```

With `TROUPE_HOME` set, the skills folder is `TROUPE_HOME/skills`. User skills are plain text
and carry no authority: an instruction in a skill cannot approve anything, and the capability a
skill names still decides its own tier.

## The `skills.*` capabilities

| Capability | Tier | Arguments | Returns |
| --- | --- | --- | --- |
| `skills.list` | Read, idempotent | none | `skills`: `{name, description, source ("builtin" or "user"), argument_hint}` |
| `skills.get` | Read, idempotent | `name` | `name`, `description`, `source`, `argument_hint`, and the full Markdown `body` |
| `skills.search` | Read, idempotent | `query` | `skills` whose name, description or body contains the query (case-insensitive) |

An unknown name is `not_found`. The CLI's `troupe skills [name]` calls `skills.list` or
`skills.get`; the web API serves the same list at `GET /api/skills`.

## Built-in skills

Eighteen built-in skills ship inside the binary as plain text. No external account or
server is contacted to read them. Each one names troupe capabilities (`media.*`,
`studio.*`, and the rest) and the argument names those capabilities take. Every model
name, account step, and vendor command was replaced with the troupe capability that
does the same job, plus a plain note on what the OpenRouter-backed primitive can and
cannot do.

| Built-in skill | Job |
| --- | --- |
| `brandkit` | Brand kits: palette, type, tone |
| `faceless-video` | Faceless explainers and product videos |
| `generate`, `ugc-reel`, `hook-variants` | Generation, UGC reels, and hook variants |
| `marketplace-cards` | Marketplace product cards |
| `product-photoshoot` | Product photo sets |
| `identity` | Persistent character identity |
| `youtube-thumbnail` | YouTube thumbnails and covers |
| `publish` | Publishing steps, human only |
| `browser`, `prompt-guide`, `production-team`, `microdrama`, `mini-studio`, `edit-tools`, `mcp-client`, `templates` | Written for this platform: the browser agent, the prompt rules, and the production workflows |


