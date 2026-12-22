---
name: prompt-guide
description: >-
  How to write prompts that land on troupe's models - image, video and speech prompt structure, camera moves, negatives and reference use. Use when: writing or debugging a prompt, or when a generation keeps missing the mark.
argument-hint: "[what you are prompting]"
allowed-tools: troupe
---

# Prompt guide

One page of house rules for prompts.

## Image prompts

Structure, in order: **shot** (close-up, wide, POV), **subject + action**,
**setting + time of day**, **light**, **texture/materials**, **palette + mood**,
**lens/film cues**. 50-120 words, present tense, declarative.

Example:

> Close-up POV of a woman sipping iced coffee through a straw in a sunlit
> kitchen. Warm morning light through the window, condensation on the glass,
> soft shadows, fresh and relaxed mood, 35mm, natural texture.

- No `--ar` or negative-prompt syntax; aspect ratio and version are request
  parameters, not prompt text.
- When a persona is attached, do not redescribe the face: the reference holds it.

## Video prompts

- Add the **camera move** explicitly: `slow push-in`, `pull-out`, `orbit`,
  `crane up`, `pan left`, `handheld`, `locked-off`, `whip pan`. "Cinematic" alone
  does not move the camera.
- `slow push-in` or `pull-out` are the safest defaults.
- Describe one continuous action; keep the beat simple enough for 4-10 seconds.

## Speech and voice

- Write the line the way it is spoken: short sentences, contractions, one thought.
- Use `instructions` for delivery ("warm and upbeat, close to the mic").
- A persona's `voice` (`model`, `voice`) is used automatically when you pass it.

## Figures to remember

- ~2.5 words per second of spoken runtime.
- A hook is 6-14 words, said in the first 1-2 seconds.
- Image prompt 50-120 words; video prompt 20-60 words.
