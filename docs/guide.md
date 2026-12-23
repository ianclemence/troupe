# troupe guide

troupe is a local studio for AI video: short-form UGC ads, recurring creator characters and vertical microdramas. You describe what you want, the studio makes it, and every paid action waits for your approval unless you have turned on go mode for an automation.

This guide walks through the whole platform in the order you would use it: setting up, making a character, generating a clip, scripting a microdrama, automating a series and connecting other agents. Every section uses real examples you can type as written.

## Start troupe

Open the studio with one command.

```bash
troupe web
```

This starts the local server and opens the app at `http://127.0.0.1:4317/` in your default browser. The app keeps running for as long as that terminal stays open. Run `troupe app` instead and troupe opens the same app in its own window. The window and the browser show the same screens and share the same data.

The app is reachable from your phone or another device on the same network or tailnet: `troupe web` prints the address to open, for example `http://192.168.1.50:4317/`. The page is token-protected. To limit it to this computer, start it with `troupe web --no-lan`.

All your work is stored under `~/.local/share/troupe` on Linux and macOS, or `%LOCALAPPDATA%\troupe` on Windows. Set `TROUPE_HOME` to keep it somewhere else.

To see what the machine has and what is missing, run:

```bash
troupe doctor
```

The doctor lists whether the OpenRouter key is set, whether ffmpeg and the browser tool are on the PATH, and the current model settings.

## Connect your provider

Nothing generates until you add a key to a provider. Open **Providers** in the sidebar.

OpenRouter is the main provider. One key gives you writing, images, video, voice and every creative tool. To get one, open openrouter.ai, sign in, then choose **Settings → API Keys → Create key**. Paste the key into the OpenRouter card and press **Save key**. The key is written to `settings.toml` in your troupe folder with owner-only permissions. The app never shows it again, only a masked hint.

Add credit at **Settings → Credits** on OpenRouter. A key with no credit fails every call.

BeatAPI is optional. The mini studio uses it for talking-anchor clips in **Scripts & clips** when it is configured. Create a key at beatapi.io under **Dashboard → API Keys**, paste it into the BeatAPI card and press **Save key**. A new BeatAPI account starts on free credit; a top-up unlocks the paid video models.

Press **Test providers** after saving a key. troupe asks each provider for its model list and reports the count. This costs nothing.

## Choose the model for each job

Below the provider cards is the table **Which model does which work**. It sets the default model for five jobs:

| Job | What it does | Recommended first choice |
| --- | --- | --- |
| Text | Scripts, hooks, captions, series plans | `deepseek/deepseek-chat` |
| Image | Stills, edits, upscales, angles, effects | `bytedance-seed/seedream-4.5` |
| Video | Generated clips and talking anchors | `bytedance/seedance-2.0` |
| Speech | Voiceover and narration | `elevenlabs/eleven-v3` |
| Voice | Default voice id | `af_bella` |

Type into a row or pick a model from the list that appears as you type, then press **Save**. The defaults save to `settings.toml`. You do not have to change them.

Each generation tool also has its own **Model** menu. That choice applies to one run only and resets to your default next time. Change the default in Providers and the change reaches every tool at once. Change it inside a tool and only that run uses the new model.

The **Limit in dollars** field is a hard cap on total spend across all providers. When the ledger reaches the cap, troupe refuses every further call before it spends. Set it to `0` to remove the cap.

## Make your first image

Open **Home**. The composer is the fastest way to make a single image or clip.

1. Pick **Video** or **Image** on the left edge of the composer.
2. Type what you want to see. For example: `A close-up portrait of a young woman at golden hour, warm rim light, soft breeze moving her hair, 85mm lens`.
3. The five chips at the top set references, film setup, camera, palette and lighting. Leave a chip on **Auto** and the model decides.
4. Set the model, resolution, ratio and length in the bottom row.
5. Press **Generate**.

troupe shows the price next to the button, for example `+ ~$0.50`. Pressing **Generate** opens a confirmation card with the exact plan. Nothing is charged until you press **Approve**. After the approval the image appears in the dialog and in **Generations**. A video takes longer. troupe submits the job, the bar at the bottom right says the clip is rendering, and you can move on to another tool. When the clip finishes, the bar clears and the clip lands in **Generations**.

### Attach a reference image

Drag an image file onto the composer, or press the paperclip button. The file is saved to your **Assets** library and shown as a thumbnail above the prompt. When you press **Generate**, the image is sent to the model as a reference. You can attach up to six. Press the small × on a thumbnail to remove it.

## Your Assets library

**Assets** holds every photo, clip and voice file you want to reuse across tools and projects. Think of it as your asset shelf: upload once, pick it anywhere.

To add files, open **Assets** and press **Upload**, or drop files onto the page. You can upload PNG, JPG, WebP, GIF, MP4, MOV, MP3 and WAV. Each file appears as a card with a name. Click the name to rename it. Type a word in the `+ tag` box and press Enter to tag it, so you can search for it later. Press × on a tag to remove it. To delete a file, press the trash icon on its card and confirm. An uploaded file leaves your disk; a generated file stays in **Generations**.

Every image tool reads from Assets. Instead of pasting a link, press **Choose image** and pick a card, or press **Upload** to add a new file. The tool accepts a pasted public `https://` link too, for images that live somewhere else.

## Characters

A character is a person the studio keeps consistent across every image, clip and episode: a face, a voice and a tone. Open **Characters** to see all of them.

troupe ships with two characters, Margo and Dev, and they appear here as **pack** characters. A pack character is a folder in `characters/<id>/` with a `character.json` and reference photos. You edit a pack character's full description and looks in that folder. Its card in the app mirrors the folder.

### Make a new character

Press **New character** and fill in the form:

1. **Name** and **Handle**. For example `Maya` and `@maya.makes`.
2. **Reference photos**. Press **Upload photos** and pick five to twenty clear photos of the same face: front, three-quarter left, three-quarter right, a smile and a profile. You can also press **Pick from Assets** to choose photos you already uploaded, or paste public links, one per line. Photos are listed as thumbnails; press × on one to remove it.
3. **Voice id** and **Tone**. Use a voice id the provider knows, for example `af_bella` or `alloy`, and describe the tone in a few words, for example `warm, casual, friend-next-door`.
4. **Palette**. Optional brand colours as hex codes, for example `#1f6feb, #0a0f1a`.

Press **Create character**. The character appears in the list and can be cast anywhere.

### Use a character in a prompt

Type `@` in the Home prompt and choose the character from the menu, or write `@maya` directly. troupe attaches that character's identity photos to the generation. The face from the photos comes back in the result.

The **Characters** page also lets you open a character to see its photos and voice, cast it in a reel, or delete it. A character you created can be deleted; a pack character cannot. Remove the folder under `characters/` instead.

### Identity refs

The **Identity refs** tool in the Tools list does the same job in one step: name, photos, voice and tone, then **Train identity**. It creates a character for you. Use it when you already have a good set of photos and want to save them quickly.

## Make a UGC reel

The **UGC Reel** tool builds a complete short video from a brief: script, visual, voiceover and caption.

1. Choose the **Character** who stars.
2. Type the **Product or topic** and a short **Brief**. For example: product `Glow Ritual vitamin-C serum`, brief `30-something creator, skeptical about serums, won over by the glow`.
3. Pick the **Platform** and **Seconds**. TikTok, Reels and Shorts are all vertical.
4. Pick **Video** for a generated clip or **Image stills** for a slideshow.
5. Press **Produce reel** and approve the plan.

troupe writes the script, generates the clip or stills, records the voiceover in the character's voice and drafts the caption. The result appears on the right with a **Render reel** button. Press it to join the assets into one vertical MP4. The finished video sits in **Generations**.

Publishing is separate and always needs your approval. Open the finished reel and press **Publish**. When the platform credentials are not set, troupe records the attempt as not posted instead of failing.

### Marketing and ad variants

**Marketing** turns a product into a platform-ready UGC ad. Pick a hook format from the list, describe the product, and press **Create ad reel**. troupe fills the hook and runs the reel pipeline.

**Ad variants** produces two or more complete reels for the same product, each with a different opening hook. Compare them side by side and pick the one to publish.

**Faceless** makes a narrated explainer with no creator on camera: type the topic, pick the style and length, and troupe writes the narration, generates stills and renders the reel.

## Edit and restyle an image

Six tools work from an image you choose from Assets or upload:

- **Edit image**. Type an instruction such as `Replace the background with a sunlit kitchen, keep the subject and lighting`.
- **Upscale**. Choose 2K or 4K. The model restores fine detail.
- **Face swap**. Pick a target photo and a face photo. The result keeps the target's pose, clothing, light and background.
- **Angles**. Pick one photo and the angles you want, for example front, three-quarter left and three-quarter right. Each angle comes back as its own image.
- **Effects**. Pick a look, for example golden hour, film grain, anime, claymation, watercolor or vintage.
- **Mixed media** and **Remove background**. Remix a photo in a collage, comic or pixel style, or cut the subject onto a transparent background.

Each tool has an optional **Model** menu if you want to change the image model for that run.

These tools are edit-model prompts, not dedicated models: face swap is one edit prompt with the
target and face attached, and there is no brush, mask, layer or video face swap. Describe what
you want changed in words and pick clean, well-lit photos where the face is clearly visible.

**Audio** under Tools speaks text through the speech model. Music and sound effects are not
wired: the tool refuses those kinds. For a voice in a reel, the reel's voiceover is the speech
step.

## Scripted clips and the mini studio

**Scripts & clips** runs a different kind of production: a beat script for one character that troupe renders beat by beat with the character's own photos.

A script is a beat sheet: each beat has a start and end time, an optional expression, the line the character says and the on-screen text. The page lists your pack characters and their scripts. Press **Render preview** to see the whole clip built from the character's photos with no provider calls and no spend.

A live render uses the provider for generated stills and voice and asks for approval first. When a render finishes, the result shows a check passed badge or tells you what the check found. A clip that fails the check is saved as `qa_failed.mp4` and never enters your library as finished work.

## Hooks

A hook is the first line of a short video. **Hook formats** gives you ten built-in formats that tend to travel, such as POV, Before and After, Day N and Ranking by Tier. Each card shows the fill-in template, real examples, the first visual beat and the reach it usually earns.

Press **Fill this template**, fill the blanks, and troupe returns the opening line. A hook
format supplies the opening line only; the score next to a format on the page is the reach
multiple observed in the source sample, not a prediction for your video.

### Get a recommendation

Type what you are making into the **Recommend a format** box. For example `hair oil UGC for dry frizzy hair` or `booktok review of a mystery novel`. Press **Recommend**. troupe scores every format against your words and returns the three best fits, each with a marker on the card and a line saying why it was picked.

### Add your own format

Press **Add format**. Give it a name, a template with the blanks in `[brackets]`, an optional description, an example and the tags it suits, for example `book, ugc, opinion`. For example:

- Name: `Unpopular opinion`
- Template: `Unpopular opinion: [Opinion]. Here's why.`
- Example: `Unpopular opinion: book quotes are lazy.`

Press **Save format**. Your format appears with the built-ins, gets recommended when it fits, can be filled like any other, and can be deleted with the trash icon.

## Microdramas and series

A project is a production: a campaign, a series or a microdrama. A project holds episodes, an episode holds scenes, and a scene holds shots.

### Start a project

Open **Projects** and press **New project**. Give it a title, a kind (UGC, Series, Microdrama or Campaign) and a brief. For example:

- Title: `The Midnight Bakery`
- Kind: `Microdrama`
- Brief: `A vertical microdrama about a baker who inherits a cursed recipe. Warm, cosy, a little eerie.`

Press **Create project**. troupe opens the project.

### What is next

The top of a project always tells you the next move.

- With no episodes yet, it offers **Plan the series**: the writing model turns the brief into episodes, scenes and shots.
- With a planned episode, it offers **Produce & render**: troupe generates the shots and dialogue voiceover, then joins the clip into one vertical video. An episode that is already produced offers **Render episode** instead.
- With every episode rendered, it offers **Plan next episode**: the team writes the next part of the story.

The bar under that line shows how many episodes are rendered. Press **Produce all** to run every unrendered episode in one go.

The episode list below shows each episode with its scenes: the setting, the action, the dialogue in quotes and the shot prompt. Each episode also has its own **Produce episode** button, which produces and then renders it.

### Edit or remove a project

From the project, press **Rename** to change the title. Press **Delete** to remove the project with its episodes, scenes and shots. Your generated files stay in **Generations** and **Assets**. Deleting is destructive, so troupe asks you to approve it first.

## Automation

Automation keeps a project moving on a schedule. Turn it on inside a project under **Automation**. The full rules are in [automation.md](automation.md).

1. **Schedule**. Write it the way you say it: `every 6h`, `daily 09:00`, `weekdays 09:00` or `mon,wed,fri 18:00`.
2. **When it runs**. Choose one of two modes. **Stop at a plan for my approval** means every run ends at a plan and waits for you. **Director goes ahead within limits** means the team produces and renders on its own until a limit stops it.
3. **Max runs per day**. The default is three.
4. **Budget**. An optional dollar cap for this automation. When it is empty the project uses the settings cap.
5. **Visuals**. Video clips or image stills.
6. **Pause after failures**. The default is two.

Press **Turn on automation**. The automation shows in the project with its next run time and three buttons: **Run now**, **Pause** or **Resume**, and the trash icon to remove it.

Every time the clock reaches the next run, the director looks at what the project already has, picks the next piece of work and makes a plan. In plan-first mode the plan waits for your approval. Press **Review** on the amber bar at the bottom right to open it. In go mode the director produces and renders within the limits.

Four limits always apply:

- A new run never starts while the previous automation run is still working.
- When the daily limit is reached, the next run is skipped.
- When the next task would take the total spend past the budget, the run is skipped. A per-automation budget counts only that automation's runs; the settings cap counts all spend. Go mode needs a positive budget and is also capped at $2 of its own spend per day.
- After the chosen number of failures in a row, automation pauses itself and tells you what went wrong.

Publishing is never automatic. `studio.publish` stays a step only you can approve.

## Background work and approvals

The bar at the bottom right shows anything running or waiting on you, on every screen. A video clip, a reel, an image edit or an automation plan is shown there while it runs. You can open another tool and start other work; the first job keeps going.

When a call needs your approval, the bar shows an amber **Approval waiting** chip with a **Review** button. Press it to see the plan, then choose **Approve & run** or **Cancel**. The same pending approvals are in the **Approvals** button at the top right. troupe never runs a paid or destructive action without your grant, and an agent cannot approve its own request.

When a clip finishes, a short message tells you it is ready and it appears in **Generations**.

## Generations and Favorites

**Generations** collects every image, video, audio clip, render and uploaded file you made. Use the pills at the top to filter by kind and the search box to find something by prompt or model. Press a card to open it: play a video, read its prompt, copy the prompt, open the file or mark it a favorite.

**Favorites** shows only the items you starred. Star an item in Generations to find it here quickly.

## Bring other tools to an agent

troupe is built to be driven by an AI agent. Open `troupe mcp` and an agent can see and call every capability troupe has, with the same approval rules as a person. The agent sees the plan and a token for any paid or destructive action; a person approves it.

You can also connect troupe to another program's MCP server. A person adds the server with `mcp.add`, tests it with `mcp.test`, and sets its trust level:

- `ask` makes every call need a person's approval.
- `allow` lets an agent call the server directly through the trusted path.
- `deny` refuses every call.

## Command line quick reference

```bash
troupe web                     # start the app in a browser
troupe app                     # open the desktop window
troupe doctor                  # check this machine
troupe capabilities            # list every capability
troupe describe <id>           # show one capability's arguments
troupe call <id> key=value     # run any capability directly
troupe approvals pending       # see waiting approvals
troupe approvals approve <tok> # approve one
troupe ledger                  # see spend
```

Add `--yes` to a `troupe call` to approve a paid call as a person at the terminal. Env vars and the full capability list are in [reference.md](reference.md).

## Cost

Every paid action shows its estimate before it runs and is recorded in the **Spend** section of **Providers**. The estimate is conservative. The actual charge from the provider is recorded when the provider reports it. The number in Spend is a running tally, not a bill; your provider account has the final numbers.

The fastest way to keep costs low: keep the text model on a cheap model such as `deepseek/deepseek-chat`, preview clips in **Scripts & clips** before a live render, use image mode when a clip is not needed, and set a budget in each automation.

## Where to go next

- [mini studio](mini-studio.md)
- [projects and series](projects.md)
- [hooks](hooks.md)
- [reference: every capability, setting and env var](reference.md)
- [automation](automation.md)
