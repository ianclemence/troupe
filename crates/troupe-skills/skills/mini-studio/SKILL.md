---
name: mini-studio
description: >-
  Produce a scripted creator clip from a character pack: a character folder with reference
  stills, a beat script with looks and a promo feature, beat routing, clip assembly, QA and
  a cost ledger. Use when: "render a clip", "beat script", "character pack", "margo clip",
  "mini studio".
argument-hint: "[script-id] [--mode preview|live]"
allowed-tools: troupe
---

# Mini studio (packs)

A character pack is `characters/<id>/character.json` plus `refs/`. A clip script is
`content/<character>/<clip>.json`: beats with timestamps, a look, an optional
expression and a promo feature.

## Capabilities

- `cast.list`, `cast.get`, `cast.resolve`, `cast.validate` inspect a character pack.
- `script.list`, `script.get`, `script.validate`, `script.compose` handle scripts.
- `promo.list`, `promo.get` list the promo features.
- `beat.plan` shows the routes, cost estimate and QA-relevant details with no spend.
- `beat.generate` renders the clip. `mode: "preview"` uses the pack's stills and costs
  nothing; `mode: "live"` calls the providers. The plan reports the mode that will run.
- `beat.clips`, `beat.cost` list finished clips and their per-clip cost ledger.

## Checklist before a live render

1. `cast.validate` passes and every beat expression exists in the pack (a typo is an
   error, not a silently dropped reference).
2. `script.validate` passes.
3. `beat.plan` with the same `mode` you will use. In live mode it shows an estimate.
4. `beat.generate` with `mode: "live"`. The result reports `qa.ok`, `qa_failed`,
   `fallbacks`, `placeholders` and `degraded`. A failed QA never leaves `final.mp4`:
   the clip is saved as `qa_failed.mp4` and not recorded as a finished asset.
5. The voice is the configured provider voice (a pack label like `margo_v1` falls back
   to the settings voice). Change providers and models with `provider.status` and
   `provider.configure`.
