---
name: microdrama
description: >-
  Build a vertical microdrama (Chinese-style short series) from a brief: episodes,
  scenes with dialogue, shot prompts in the six-part phone-video format, clips, voice
  and a rendered episode. Use when: "microdrama", "short drama series", "vertical
  drama episodes", "episode 1".
argument-hint: "[project] [episodes] [scenes]"
allowed-tools: troupe
---

# Microdrama

A microdrama is a project of episodes; an episode is scenes; a scene has a setting,
an action, one or two short dialogue lines, a cast persona and one or more shots.

## Capabilities

- `project.create`, `project.get`, `project.list` for the production.
- `series.plan` asks the text model for a JSON outline and stores episodes, scenes
  and shots. One call for the whole series.
- `episode.produce` generates shots (submitted clips or stills) and dialogue voiceover.
  It does not render.
- `episode.render` polls shot jobs, downloads the clips, joins them in order and muxes
  all dialogue audio. It marks the episode `rendered` only when every shot made it in.
- `production.plan` and `production.produce` run the same pipeline with the production
  team's budget stop and six-part prompts.
- `production.prompt` builds the house six-part shot prompt with no spend.

## Flow

1. `project.create` with a `title`, `kind: "microdrama"` and a `brief`.
2. `series.plan` with the project, `episodes`, `scenes`, and optional `cast` persona ids.
3. Review the shots (`project.get`). Rewrite any plain prompt with `production.prompt`.
4. `production.produce` (or `episode.produce` then `episode.render` per episode).
5. Check the render result: `state` must be `rendered`. Anything else names the
   unresolved job ids in `notes`.

## Writing the shots

Every shot prompt uses the six parts in this order: camera, setting, creator, script,
imperfections, audio. The cinematographer adds them automatically in
`production.plan`. The script part carries one timestamped line every 5-6 seconds,
each with what the character is doing and the exact line in quotes.
