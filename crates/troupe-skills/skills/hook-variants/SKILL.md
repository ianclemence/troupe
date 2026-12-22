---
name: hook-variants
description: >-
  The "Hook Multiplier" - one reel, several opening hooks. Generate N complete versions that differ only in the first 1-2 seconds so you can test which hook wins. Use when: "test different hooks", "hook variants", "make 3 versions with new hooks", "which opening works".
argument-hint: "[reel run id or persona+product] [hook count]"
allowed-tools: troupe
---

# Hook variants (Hook Multiplier)

Give one reel several openings. The rest of the reel stays the same; only the
hook line (and optionally the first visual) changes.

## Capabilities

- `studio.hooks` — takes a `persona`, `product`, `brief` and `hooks` (a list of
  hook lines, or a `count` to have the model write them), produces one variant
  per hook and returns a ranked list with `script`, `visual`, `voiceover`,
  `caption` and `run_id` for each.
- `studio.reel` — produces a single reel.
- `render.reel` — renders a variant into one vertical `.mp4`.

## Workflow

1. If you have an existing reel's run id, read its script with `render.reel` /
   `studio.reel` output to know the body; otherwise use `persona`, `product` and
   `brief` directly.
2. Call `studio.hooks` with either `hooks: ["...", "...", "..."]` (explicit hook
   lines) or `count: 3` to let the model write N hook options in the persona's
   tone.
3. Review the ranked variants. Pick the winner (highest hook/score) and render it.
4. Publish with `studio.publish` after a human approves.

## Hook craft

- A hook is the first 1-2 seconds and 6-14 words.
- Strong openers: a question, a bold claim, a surprising number, "POV:", "You
  don't need...", "I tried X for 30 days".
- Make each variant a genuinely different *angle* (problem, curiosity, social
  proof, contrarian), not a rephrasing of the same sentence.
- Score each variant by hook strength, clarity and fit to the persona voice;
  keep the top three only when the user asks for a set.
