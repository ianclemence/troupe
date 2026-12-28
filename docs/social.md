# Social accounts & publishing

Troupe makes the video, but it does not publish it automatically. Connect
a TikTok, YouTube, or Instagram account in the app. Then use **Publish** to
send a finished reel or image to the accounts you choose, or schedule it for a later time.

## Connect an account

Open **Social accounts** from the sidebar or the **Manage accounts** button on Providers.
Select the platform card, enter the account details, and provide an access token for that platform.
The token proves which account troupe may use. Creating the token in the platform's developer site
is separate from signing in to troupe and giving it permission to make the request in your name.
You can add another account on the same platform with a different label.

Tokens are stored in an owner-only `social.env` file in your troupe folder.
The app shows a masked version, such as `tok_fak…7890`. Never put a token in a caption,
a prompt, or a shared screenshot. The platforms use different access and permission requirements:

| Platform | Credential to paste | Also needed |
| --- | --- | --- |
| TikTok | Content Posting API access token with permission to post | The video file can upload from this computer. Check the account's posting permissions if upload is refused. |
| YouTube | Data API v3 access token with permission to upload videos | The video file can upload from this computer without a public link. |
| Instagram | Graph API access token with permission to publish content | An Instagram professional account, its numeric user ID, and a public `https://` URL to the video (see below). |

The environment variables `TIKTOK_ACCESS_TOKEN`, `YOUTUBE_ACCESS_TOKEN`, and
`IG_ACCESS_TOKEN` with `IG_USER_ID` are another way to provide credentials.
When no stored account is chosen, the environment account is used. **Disconnect**
removes the selected account's stored token immediately. Other accounts on that platform keep their own entries.

## Publish

Open a finished reel or image in **Generations** and press **Publish**. The dialog
covers the accounts you select and asks you to approve the request before posting. Fill in:

1. **Caption**. The field is prefilled with the reel or asset caption. Check and edit it.
   When disclosure is on, the `#ai-generated` label appears in the caption text. Troupe does not send a separate disclosure flag to the platforms. Follow each platform's own labeling rules.
2. **Post to**. Select one account, or several accounts, including more than one on the same platform.
3. **Visibility**. Select the privacy you want. TikTok can restrict who can see a post; whether it allows your chosen setting depends on the account and permissions. YouTube offers private, unlisted, or public posts.
4. Press **Post now**, or tick **Schedule for later** and choose the time. A post is sent when its scheduled time arrives and the troupe server is running. Use **Upcoming** in **Posts** to review or cancel pending schedules.

### Carousels

A carousel is a post with several images that a viewer can move through. Open the Publish dialog for an image and press **Add images** to select more. Instagram supports this format and needs a public `https://` URL for each image. TikTok and YouTube do not support this kind of carousel in troupe. If a selection includes unsupported platforms, read the result before assuming every platform accepted the post.

### The Instagram public-URL requirement

Meta’s Graph API fetches your video from a public URL, it cannot reach a
file on your laptop. Three ways to satisfy it:

- Pass the file as an `https://` URL directly (`social.post` `files[]`), or
- Set `IG_VIDEO_URL` for a previously hosted copy, or
- Set `SOCIAL_PUBLIC_BASE_URL` to a public tunnel/domain fronting this
  troupe server (plus `SOCIAL_PUBLIC_BASE_TOKEN` if your media route needs
  its token) and troupe builds the URL from the file path under `outputs/`.

TikTok and YouTube need none of this, troupe uploads the file directly.

## Posts: manage what went out

**Posts** is the content manager: everything you publish or schedule from
troupe, in three sections.

- **Upcoming**, scheduled posts with their time, account, and visibility.
  Cancel any of them before they go.
- **Published**, what actually posted, with the live post link where the
  platform returned one, plus view/like counts once refreshed.
- **Failed**, the reason, and a **Retry** button that re-runs the post
  under a fresh approval.

Press **Refresh stats** to pull current counts: YouTube views/likes,
TikTok view/like counts, Instagram reach/likes, and any saved counts are
shown inline.

## Bulk scheduling

In **Generations**, press **Select**, tick as many assets as you like, then
**Schedule selected**: pick accounts, a start time, and how far apart to
space them (all at once, hourly, every 6 hours, or daily). One approval
queues the whole batch; manage or cancel items afterwards in Posts.

## Agents and the API

The same operations can be used by an agent through the HTTP API, the CLI, or MCP.
They include `social.accounts`, `social.connect`, `social.post`, `social.scheduled`,
`social.cancel_schedule`, `social.retry_post`, `social.stats`, and `social.tick`.
Connecting accounts is human-only. Posting and scheduling require a person's approval and an idempotency key.
The key identifies a request so that a retry of that same request does not create another post.
A new post, even with the same caption or file, needs a new request and approval.

## Troubleshooting

**“Not connected” after pasting a token.** Check that the platform card shows
**Connected** and the new account appears underneath it. If you provide the token
as an environment variable instead, restart troupe after changing it.

**Instagram says it needs a public URL.** Host the finished file at a link the public can reach,
or use the `SOCIAL_PUBLIC_BASE_URL` setting described above to provide the base address for troupe's media links.
TikTok and YouTube do not need that public link for a file upload.

**A post is stuck in Upcoming.** Its time hasn’t come, or the server tick
hasn’t run (every 30 seconds while troupe is open). Cancel and re-schedule
if the file or account changed.

**Retry says the account is gone.** The connected account was disconnected
or its token was removed. Open **Social accounts**, connect the account again,
then select **Retry**. The retry is a new request and needs approval.
