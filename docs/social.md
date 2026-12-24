# Social accounts & publishing

Troupe creates the work; this page is how it leaves the building. Connect
TikTok, YouTube, Instagram, or Bluesky once, then publish or schedule any
reel or asset from the Publish dialog — no env vars, no restart, no
re-uploading by hand.

## Connect an account

Open **Providers → Social accounts** (or **Social accounts** in the
sidebar) and paste an access token for the platform. Tokens are stored in
an owner-only `social.env` file in your troupe folder and are only ever
shown masked (`tok_fak…7890`). What each platform needs:

| Platform | Credential to paste | Also needed |
| --- | --- | --- |
| TikTok | Content Posting API access token | Nothing — file upload works locally |
| YouTube | Data API v3 access token | Nothing — resumable file upload |
| Instagram | Graph API access token | IG user id, and the video at a public `https://` URL (see below) |
| Bluesky | App password (bsky.app → Settings → Privacy and Security → App Passwords) | Your handle, e.g. `you.bsky.social` |

You can connect **several accounts per platform** (up to 16 each), labelled
so you can tell a main account from a test one. Environment variables
(`TIKTOK_ACCESS_TOKEN`, `YOUTUBE_ACCESS_TOKEN`, `IG_ACCESS_TOKEN` +
`IG_USER_ID`, `BLUESKY_HANDLE` + `BLUESKY_APP_PASSWORD`) still work and act
as the default account when no stored account is picked. **Disconnect**
removes the stored token immediately.

> [!NOTE] Connecting is human-only by design: an agent can post to accounts
> you connected, but it can never attach its own accounts.

## Publish

From any reel or asset, press **Publish**. One dialog covers every account
you tick, under a single approval:

1. **Caption** — prefilled from the reel/asset. Posted as-is; the
   `#ai-generated` label is already in the caption when disclosure is on
   (platforms receive no separate disclosure flag).
2. **Accounts** — tick any combination, including several on one platform.
3. **Visibility** — public by default. TikTok also offers friends/private
   (checked against what your account may use); YouTube offers
   private/unlisted.
4. **Post now**, or tick **Schedule for later** and pick a time.

Scheduling queues the post; the server tick publishes it when due and
records the result. Nothing posts at a time you didn’t approve.

### Carousels

Add images in the Publish dialog (“Add images”) to post a carousel instead
of a single video:

- **Instagram**: child containers + carousel container (needs a public
  `https://` URL per image — see below).
- **Bluesky**: multi-image embed, up to 4 images.
- **TikTok / YouTube**: carousels aren’t supported; troupe says so and
  posts nothing rather than half a carousel.

### The Instagram public-URL requirement

Meta’s Graph API fetches your video from a public URL — it cannot reach a
file on your laptop. Three ways to satisfy it:

- Pass the file as an `https://` URL directly (`social.post` `files[]`), or
- Set `IG_VIDEO_URL` for a previously hosted copy, or
- Set `SOCIAL_PUBLIC_BASE_URL` to a public tunnel/domain fronting this
  troupe server (plus `SOCIAL_PUBLIC_BASE_TOKEN` if your media route needs
  its token) and troupe builds the URL from the file path under `outputs/`.

TikTok and YouTube need none of this — troupe uploads the file directly.

## Posts: manage what went out

**Posts** is the content manager: everything you publish or schedule from
troupe, in three sections.

- **Upcoming** — scheduled posts with their time, account, and visibility.
  Cancel any of them before they go.
- **Published** — what actually posted, with the live post link where the
  platform returned one, plus view/like counts once refreshed.
- **Failed** — the reason, and a **Retry** button that re-runs the post
  under a fresh approval.

Press **Refresh stats** to pull current counts: YouTube views/likes,
TikTok view/like counts, Instagram reach/likes, and Bluesky likes are
stored on the post record and shown inline. Bluesky has no public view
count, so only likes appear there.

## Bulk scheduling

In **Generations**, press **Select**, tick as many assets as you like, then
**Schedule selected**: pick accounts, a start time, and how far apart to
space them (all at once, hourly, every 6 hours, or daily). One approval
queues the whole batch; manage or cancel items afterwards in Posts.

## Agents and the API

Everything on this page is also a capability an agent can discover and
call — `social.accounts`, `social.connect` (human-only), `social.post`
(schedule or publish now), `social.scheduled`, `social.cancel_schedule`,
`social.retry_post`, `social.stats`, `social.tick` — over the HTTP API, the
CLI (`troupe call social.post …`), or MCP (`troupe_invoke`). Posting and
scheduling are approval-gated and require an idempotency key, so an agent
can prepare and queue work but a person approves every post, and a retried
request can never double-post.

## Troubleshooting

**“Not connected” after pasting a token.** Check the platform card shows
*Connected* and the account row appears beneath it. If you set the token as
an environment variable instead, restart troupe after changing it.

**Instagram says it needs a public URL.** That’s the requirement above —
host the file or front troupe with a public base URL. TikTok and YouTube
don’t have this limitation.

**A post is stuck in Upcoming.** Its time hasn’t come, or the server tick
hasn’t run (every 30 seconds while troupe is open). Cancel and re-schedule
if the file or account changed.

**Retry says the account is gone.** The connected account was disconnected
or its token removed. Reconnect in Providers, then Retry again.
