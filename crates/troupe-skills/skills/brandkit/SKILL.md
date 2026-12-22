---
name: brandkit
description: >-
  Create a complete visual brand system - palette, logo mark, typography, social templates, packaging, signage. Use when: "create a brand kit", "make a visual identity", "design a logo and brandbook", "apply this logo to branded assets".
argument-hint: "[brand brief] [deliverables]"
allowed-tools: troupe
---

# Brand kit

A brand kit is the palette, type, tone and logo marks a persona's content
should use. troupe stores it on the persona (`brand_kit`) and reuses it in
every image and caption.

## Capabilities

- `media.image` — generate logo concepts, mockups, social templates (use a
  Recraft model slug for vector-like marks, e.g. `recraft/recraft-v4` or a
  model that supports SVG output).
- `media.text` — write the tone-of-voice guide: two adjectives, do/don't lines,
  three example captions.
- `persona.set` — save the palette and tone to the persona's `brand_kit`.
- `media.speech` — optional brand voice sample.

## Workflow

1. **Brand brief.** Name, audience, three adjectives, one or two reference
   images or words.
2. **Palette.** Ask `media.text` for a 5-colour palette (hex) and a type pairing.
3. **Logo.** `media.image` 2-4 concepts, `aspect_ratio: "1:1"`; prefer a model
   that outputs vector-like marks for a logo.
4. **Tone.** `media.text` writes the voice: adjectives, do/don't, example lines.
5. **Save it.** `persona.set` with `brand_kit: { palette, type, tone, logo }`.

## Rules

- Preserve any supplied official asset (logo, font) as-is: never regenerate it.
- A brand kit is used by `media.image` captions and `studio.reel` script tone.
- Keep the palette to 5 colours and the type to two families.
