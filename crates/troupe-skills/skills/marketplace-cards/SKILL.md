---
name: marketplace-cards
description: >-
  Generate marketplace product listing images - a compliant main image, secondary product images and A+ style content modules. Use when: "marketplace listing images", "product detail cards", "Amazon/Etsy listing photos", "A+ content", "sales-ready product visuals".
argument-hint: "[product] [marketplace]"
allowed-tools: troupe
---

# Marketplace cards

Sales-ready listing images for a marketplace: a clean main image, supporting
secondary images and A+ content.

## Capabilities

- `media.image` — generate the listing set (`prompt`, `aspect_ratio: "1:1"`,
  `resolution: "2K"`, `references` for the product).
- `media.text` — write the listing title, bullet points and A+ copy.
- `product-photoshoot` skill — for lifestyle and hero shots beyond the listing.

## Workflow

1. **Main image.** Product centered on a pure white background, no text or
   props; product fills ~85% of the frame. This is the marketplace-compliant
   main image.
2. **Secondary images.** 3-6: lifestyle, close-up detail, dimensions/infographic,
   what-is-in-the-box, use-case. Keep the product identical to the main image.
3. **A+ copy.** `media.text`: title (under marketplace limits), 5 bullets,
   a short brand story.
4. **Check.** Every listing image must be truthful: no props the package does
   not contain, no unrealistic size claims.

## Rules

- The product reference image is the source of truth for shape and labels.
- Main image: white background, no text, no lifestyle context.
- Secondary images can have text overlays; keep them legible at listing size.
