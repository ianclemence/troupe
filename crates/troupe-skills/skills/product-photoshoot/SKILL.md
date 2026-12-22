---
name: product-photoshoot
description: >-
  Generate brand-quality product images - studio shots, lifestyle scenes, hero banners, Pinterest pins, ad creative, virtual try-on. Use when: "product photo", "studio shot", "lifestyle image", "hero/banner", "ad creative", "virtual try-on", "model wearing the product".
argument-hint: "[mode] [prompt]"
allowed-tools: troupe
---

# Product photoshoot

Brand-quality product visuals with the configured image model.

## Modes

| Mode | Use for |
| --- | --- |
| `product_shot` | clean studio shot on a neutral surface |
| `lifestyle_scene` | product in use in a real environment |
| `closeup_product_with_person` | a hand holding or using the product |
| `hero_banner` | a wide, text-ready banner with space for a headline |
| `moodboard_pin` | a Pinterest-style flat lay |
| `social_carousel` | a set of consistent images for a carousel |
| `ad_creative_pack` | a small set of different ad angles |
| `virtual_model_tryout` | a person wearing the product |
| `conceptual_product` | a surreal, levitating or splash concept |
| `restyle` | re-shoot an existing product photo in a new style |

## Capabilities

- `media.image` — generate the shots (`prompt`, `model`, `aspect_ratio`,
  `resolution`, `n`, `references` for the product photo).
- `persona.set` / `persona.get` — when a recurring person should appear, attach
  a persona's identity references instead of describing a face.

## Workflow

1. Pass the product photo as a `references` URL so the shape and label stay
   faithful. Describe the scene around it: surface, light, background.
2. Pick a mode and build the prompt from it:
   `"<mode>: <product> — <surface/setting>, <light>, <composition>"`.
3. Use `aspect_ratio` for placement: `1:1` feed, `9:16` story, `16:9` banner.
4. For a set, ask for `n` 2-4 with distinct compositions, then pick the best.

## Rules

- Never invent a label or logo text; let the reference image carry it.
- Keep the product dominant: the eye should land on the product first.
- For try-on, a persona whose identity references are of the right body type is
  more faithful than a prose description.
