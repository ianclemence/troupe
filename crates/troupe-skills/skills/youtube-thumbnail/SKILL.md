---
name: youtube-thumbnail
description: >-
  Create high-click-through YouTube thumbnails and vertical video covers with a truthful information gap and strong text. Use when: "make a YouTube thumbnail", "thumbnail for this video", "Shorts cover", "video cover image".
argument-hint: "[video title/topic] [--ratio 16:9|9:16|4:5]"
allowed-tools: troupe
---

# YouTube thumbnail

A cover image that earns the click without lying about the video.

## Capabilities

- `media.image` — generate the cover (`aspect_ratio` `16:9` for YouTube,
  `9:16` for Shorts, `4:5` for feed covers; `resolution: "2K"`).
- `media.text` — turn the title into a short, magnetic cover line (3-5 words).
- `persona.get` — attach the persona's identity reference so the face matches.

## Workflow

1. **Cover line.** `media.text`: one short line that names the benefit or the
   gap ("I tried X for 30 days", "The 1% trick").
2. **Concept.** One subject, one action, one emotion. Make the subject large;
   leave space for the 3-5 word text.
3. **Generate.** `media.image` with the concept, the cover line and the
   persona reference. Prefer a model that renders clean on-image text well.
4. **Variant.** A second concept with a different emotion; pick the clearer one.

## Rules

- Truthful: the thumbnail must represent what the video actually shows.
- Text: three to five words, high contrast, large enough to read at thumbnail size.
- One idea per cover; never a collage of many elements.
