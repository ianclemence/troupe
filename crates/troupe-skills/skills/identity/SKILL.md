---
name: identity
description: >-
  Set up a persona's identity - the "Soul ID" step. Train a recurring AI influencer from reference photos so the same face returns in every image and video. Use when: "create my Soul", "train my face", "make my digital twin", "build me an avatar", "set up identity for video".
argument-hint: "[name] [reference images...]"
allowed-tools: troupe
---

# Identity (persona / Soul ID)

A **persona** is troupe's recurring AI influencer. Its `identity.reference_images`
are the photos every image and video call uses to keep the same face.

## Capabilities

- `persona.set` — create or update the persona, including identity, voice, brand kit.
- `persona.get` — read one persona.
- `persona.list` — list personas.
- `media.image` / `media.video` — attach the persona's identity references automatically.

## Workflow

1. **Name.** One short name for the persona, e.g. `maya`.
2. **Photos.** Collect 5-20 clear photos of the same person: varied angles and
   lighting, face visible. Reference images are https URLs that the vision model
   can reach.
3. **Create.** `persona.set` with:
   ```json
   {
     "id": "maya",
     "name": "Maya",
     "handle": "@maya.makes",
     "status": "active",
     "identity": { "reference_images": ["https://.../1.png", "https://.../2.png"] },
     "voice": { "model": "elevenlabs/eleven-v3", "voice": "sarah" },
     "brand_kit": { "tone": "warm, casual", "palette": ["#F4E1D2", "#2E2A27"] }
   }
   ```
4. **Use it.** Any `media.image` or `media.video` call with `persona: "maya"`
   attaches those references. `studio.reel` does the same for the whole pipeline.

## Notes

- A reference image beats describing a face in prose every time.
- When you pass a persona, do not redescribe the face in the prompt; describe
  the scene, action, setting and light.
- Special angles and extreme style changes can still slightly shift the face;
  review a contact sheet before publishing.
