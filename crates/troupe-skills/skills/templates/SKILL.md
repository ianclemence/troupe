---
name: templates
description: >-
  Find, use and add prompt templates in the house six-part phone-video format. Use when:
  "template", "sample prompt", "hair oil prompt", "character sheet", "save this prompt".
argument-hint: "[template-id] or [category] [tag]"
allowed-tools: troupe
---

# Prompt templates

Templates are reusable prompts in categories (`ugc`, `product`, `microdrama`,
`character-sheet`, `thumbnail`, `other`) with tags. Built-ins ship with troupe; a user
template is a JSON file under `TROUPE_HOME/templates/<id>.json`.

## Capabilities

- `template.list` with optional `category`, `tag` and `query`.
- `template.get` returns the full prompt and the negative prompt.
- `template.add` saves a user template. Built-in ids cannot be overwritten; ids are
  lowercase letters, digits and hyphens.
- `production.prompt` builds a six-part prompt from a creator, setting, action and lines
  with no spend.

## The six parts (in order)

1. Camera: where the phone is and how it moves.
2. Setting: the lived-in room and the phone-camera look.
3. Creator: real face and skin details, not a generic compliment.
4. Script: a timestamp every 5-6 seconds, what she is doing, the exact line in quotes.
5. Imperfections: small mistakes and human details.
6. Audio: voice on a phone mic, the room, and "no music".
