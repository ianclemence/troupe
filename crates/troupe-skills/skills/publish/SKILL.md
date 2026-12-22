---
name: publish
description: >-
  Publish a finished reel to a social platform (TikTok, Instagram Reels, YouTube Shorts) or record a publication. Always a human decision: an agent can prepare and request it, never approve it. Use when: "post this", "publish the reel", "upload to TikTok/Reels/Shorts".
argument-hint: "[reel run id] [platform]"
allowed-tools: troupe
---

# Publish

Publishing is a `Remote`, `human_only` capability: `studio.publish`.

## Capabilities

- `studio.publish` — takes `run` (the reel run id), `platform`, optional
  `caption`, `account`, and `ai_disclosed` (default true). A human approves it.
- `social.status` — reports which platforms are configured (which provider
  and what is missing).
- `studio.reel` — the pipeline that produces the reel to publish.

## Workflow

1. Confirm the reel is rendered and reviewed: `render.reel` produced a file and
   the caption is final.
2. Check `social.status` — if a platform has no token configured the
   publication is still recorded but the platform call is skipped. Tell the
   user which platform is configured.
3. Call `studio.publish`. It returns an approval token for the human. An agent
   must not claim the post happened until `troupe approvals approve <token>`.
4. After approval, the capability posts to the platform if configured, and
   records the publication either way.

## Rules

- Always disclose AI-generated content when the platform policy requires it
  (`ai_disclosed: true` is the default).
- Never invent a caption; use the one the reel produced unless the user edits it.
- Do not retry a publish automatically: a post may have already landed.
