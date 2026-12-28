# Hooks

A hook is the opening of a video: the first line, the text on the first frame, and the first visual.
It gives a viewer a reason to continue watching. troupe has ten built-in hook formats with fill-in-the-blank templates.
Each format includes an explanation, example lines, an opening visual and a historical reach figure.
Use **Hook formats** in the app to pick and fill a format. The rest of this page explains the data behind the form,
the [CLI operations](#capabilities), and the reel pipeline for developers and advanced users.

## The ten formats

The table is ordered by the observed median reach multiple. The **Benchmark** column shows the reach multiple
(`reach_multiple`), then the card's breakout-post count (`breakout_posts`) and unique-account
count (`unique_accounts`).

| # | id | Template | What it does | First beat | Benchmark |
| --- | --- | --- | --- | --- | --- |
| 1 | `pov-relatable` | POV: You [Relatable Situation] | Puts the viewer inside a familiar moment; identity and context in five words. | Handheld first-person shot, hands/product in frame, instant-on caption. | 11x · 342 posts · 269 accounts |
| 2 | `before-after` | [Thing] Before and After [Change] | Contrast sells the transformation; the "after" is the promise. | Split screen or whip-cut from messy/tired to polished in the first 2 s. | 11x · 25 · 24 |
| 3 | `day-n-goal` | Day [N] of [Chasing a Goal] | Serialises a journey; day N implies a story worth returning to. | "DAY 14" timestamp card, quick progress montage, presenter or faceless b-roll. | 9.7x · 75 · 57 |
| 4 | `if-you-know-this` | If You [Situation], [Know This] | Hyper-targeted call-out; qualifying an audience makes it feel personal. | Direct-to-camera or caption, pointing gesture, situational b-roll. | 9.6x · 556 · 474 |
| 5 | `ranking-tier` | Ranking Every [Choice] by [Tier] | Ranking invites agreement or argument and holds attention. | Tier-list grid or items placed one by one; bold S/A/B/C/F labels. | 9.5x · 74 · 57 |
| 6 | `i-did-this` | I [Did This] and [What Happened] | Personal experiment with a payoff; high trust, low ad-feel. | Selfie/head or faceless hands; "48 hours later…" stamp; show the result. | 8.9x · 809 · 689 |
| 7 | `why-do-people` | Why Do People [Common Habit]? | Curiosity question about something the viewer does mindlessly; product enters as the answer. | Question on screen and spoken; puzzled look; cut to the reveal. | 8.8x · 1,028 · 831 |
| 8 | `nobody-tells-you` | Nobody Tells You [Hidden Fact] | Insider secret / curiosity gap; the viewer stays for the answer. | Hushed tone, leaning toward camera, overlay "nobody tells you this…". | 8.7x · 210 · 175 |
| 9 | `how-to-result` | How To [Get the Result] | Utility how-to; the product is the step that was missing. | Show the end result first, then "step 1…" overlays; hands/desk shot. | 8.5x · 665 · 574 |
| 10 | `item-under-price` | [Item] for Under $[Price] | Price-led discovery; value + specificity drives clicks. | Product close-up with price sticker, haul-style hands, fast three-item cut. | 8.4x · 357 · 300 |

Each format also carries example lines and an observed on-screen mix (for example
`pov-relatable`: skit 30%, talking head 27%, video 27%). `hooks.formats` returns all of it as
JSON:

```json
{
  "id": "pov-relatable",
  "name": "POV: You [Relatable Situation]",
  "template": "POV: You [Relatable Situation]",
  "fields": ["Relatable Situation"],
  "description": "…",
  "examples": ["…", "…"],
  "first_beat": "Handheld first-person shot, hands/product in frame, instant-on caption.",
  "benchmark": {
    "reach_multiple": "11x",
    "on_screen": [{"kind": "skit", "pct": 30}, {"kind": "talking head", "pct": 27}, {"kind": "video", "pct": 27}],
    "breakout_posts": 342,
    "unique_accounts": 269
  }
}
```

### About the benchmarks

The numbers come from the ten source cards, a **Volume library** observation of **TikTok
and Instagram** posts from **December 2024**. A reach multiple is the observed *median
reach versus usual reach* for that format (11x down to 8.4x); the breakout-post and
unique-account counts are the sample behind it. They are descriptive statistics of past
posts on those two platforms, not a prediction and not a guarantee: your product, persona,
editing, posting time and audience decide the outcome, and the sample sizes differ widely
between formats. Treat them as a ranking of ideas to test, and test hooks against each other
with the same reel body.

## Capabilities

| Capability | Tier | Arguments | Returns |
| --- | --- | --- | --- |
| `hooks.formats` | Read | none | `formats`: the ten built-in objects above (each tagged `source: "builtin"`) followed by your own formats (`source: "user"`). CLI: `troupe formats` (`--json` for the full data). |
| `hooks.fill` | Read | `format` (an id); optional `values`: an object keyed by the slot names (`"Relatable Situation"`, `"Thing"`, `"Change"`, `"N"`, `"Chasing a Goal"`, `"Situation"`, `"Know This"`, `"Choice"`, `"Tier"`, `"Did This"`, `"What Happened"`, `"Common Habit"`, `"Hidden Fact"`, `"Get the Result"`, `"Item"`, `"Price"`) | `id`, `hook` (the filled line) and `first_beat`. An unknown id is `not_found`. |
| `hooks.add` | Write | `id`, `name`, `template` (with `[Slots]`), optional `description`, `examples`, `first_beat`, `tags`, `use_for` | Save your own format to `TROUPE_HOME/hooks/<id>.json`. Built-in ids are refused; an existing id is refused until removed. |
| `hooks.remove` | Write | `id` | Delete one of your formats. Built-in ids cannot be removed. |
| `hooks.recommend` | Read | `about` (what you are making), optional `limit` (default 3, max 20) | The best-fitting formats, built-in and yours, each with `score` and `why`. Deterministic word matching; no model call. |

`hooks.fill` is a plain text substitution: `[slot]` is replaced by the value for that slot, and
a slot you leave out stays as `[slot]`. The template's fixed words stay: filling `pov-relatable`
with `"you got a raise"` gives `POV: You you got a raise` (a case the hook format's own test
asserts). Write the value the way the sentence needs it, "just got a raise", or edit the
line after filling. CLI examples:

```bash
troupe formats
troupe --json call hooks.formats

# values in a file: the slot map is plain JSON
cat > values.json <<'EOF'
{"Hidden Fact": "about this serum"}
EOF
troupe --json call hooks.fill format=nobody-tells-you values=@values.json
# → "hook": "Nobody Tells You about this serum"

# the whole arguments object can also come from a file with @
cat > args.json <<'EOF'
{"format": "item-under-price", "values": {"Item": "my 3 self-care essentials", "Price": "25"}}
EOF
troupe call hooks.fill @args.json
# → "hook": "my 3 self-care essentials for Under $25"
```

Passing a JSON object inline as `key={…}` is unreliable on some shells (Windows PowerShell
strips the quotes and `values` arrives as a string); the file forms avoid the quoting
entirely.

`studio.hooks` is the *Hook Multiplier*: a `Remote` capability that does not read these
formats. It takes explicit `hooks` (the lines you filled or wrote) or a `count`, and runs a
full reel per hook.

## Your own formats and recommendations

A custom format is a template with `[Slots]` in brackets, a name, and optional `tags` and
`use_for` words (`ugc`, `product`, `book`, `beauty`, `drama`, `howto`, ...). Save one in the
app on **Hook formats** under **Add format**, or with `hooks.add`. It then fills like a built-in
through `hooks.fill` and appears in `hooks.formats`.

`hooks.recommend` (the **Recommend a format** box in the app) scores every format against a
short description of the work: `product`, `topic`, `audience` or a brief. Shared words and the
format's `use_for` tags or text raise the score; built-ins get a small tie-breaker from their
observed reach multiple. Each result carries `why` (for example `suits: book, ugc`).

## How hooks feed the reels

- **Into a reel by hand.** `studio.reel` takes a free-form `brief`. Put the hook line in it,
  for example `--brief 'Hook: POV: You just found your new favourite serum. Skincare routine for tired eyes.'`
 , and the script (whose prompt asks for a spoken HOOK in the first 2 seconds) and the
  visual (whose prompt is built from the script's hook, falling back to the brief) open with
  that line.
- **Into `studio.hooks`.** `troupe hooks --persona maya --product "glow serum" --brief "skincare
  routine" --hook "POV: You just found your new favourite serum" --hook "Ranking every serum
  by how fast it works"` (or `--count 3` to have the text model write that many). Each hook
  becomes `studio.reel` with the brief suffixed `Hook: <line>`, on the same persona, product,
  platform, seconds, mode and model overrides. Each variant is a separate run (script,
  visual, voiceover, caption) that is generated separately, so judge a difference as a
  candidate for the opening line, not as a controlled experiment. Every variant carries its
  own `run_id`; the result ranks them by a score.
- **The score.** `studio.hooks` scores each hook 0–1 with a small heuristic: a base of 0.3;
  +0.15 for a question mark; +0.15 for a digit; +0.1 for starting with `pov`, `you `, `i ` or
  `the `; +0.15 for 6–14 words (or −0.2 for more than 20); +0.1 for at most 90 characters.
  The variants come back sorted highest first. It rewards the shape of the line, not the
  product or the persona, and the list is not a prediction of reach.
- **After the variants.** Pick a variant's `run_id`, call `render.reel` on that run, and
  `studio.publish` when a human decides to post. The `hook-variants` skill walks through it.

Up to ten hooks are produced per `studio.hooks` call; `count` is clamped to 1–10, and a plan
estimates about $0.60 per variant (the full reel: script, visual, voiceover, caption).

## Fill a format and turn it into a reel

1. **Pick a format** that fits the product and the job. `pov-relatable` or `i-did-this` suit a presenter or a view of someone's hands; `before-after` suits a visible change; `ranking-tier` or `nobody-tells-you` suits an explainer; `item-under-price` suits a product presentation.
2. **Fill the slots** with `hooks.fill` in the CLI, or with the **Fill this template** form in the app. Check the examples when a slot is unclear. The opening promise should match something the product or story can show. Do not invent customer testimonials; label AI presenters and ads where required.
3. **Use the line as the opening** in a `studio.reel` brief, or pass several lines to `studio.hooks` so that each variant begins with a different hook. Keep the persona, product and brief the same when comparing variants. Each variant is generated separately, so the rest of the script and visuals can differ too.
4. **Render the reel** (`render.reel`), watch it, and decide whether to publish. Publishing is a separate, human-approved step.

A hook is not a script by itself. It sets up a viewer's expectation, and the rest of the reel needs to answer it.
