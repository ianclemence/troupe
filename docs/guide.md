# troupe guide

troupe is a local studio for making short videos and still images. You enter a description or a brief, choose a tool, and review the work before spending money. Some tools make a single image or clip. Others write a script, generate several pieces, and combine them into a reel or episode.

This guide starts with installation and your first image. Later sections explain characters, reels, project planning, edits, automation, billing, and troubleshooting. The interface steps use the names you see in the app. Newer versions may change these names; check the screen if a button has moved.

## Start troupe

Install troupe from the [latest release](https://github.com/ianclemence/troupe/releases). Choose the Windows installer, the macOS disk image (`.dmg`), or the Linux package (`.deb` or `.tar.gz`). The Windows installer does not require administrator access.

After installation, open a terminal and start one of the two versions of the app:

```bash
troupe web    # Open the app in a web browser.
troupe app    # Open the app in its own desktop window.
```

The desktop window saves its size, position, and page zoom. Only one desktop window runs at a time. Use `Ctrl+Q` on Windows and Linux or `Cmd+Q` on macOS to quit it. Use `Ctrl` or `Cmd` with `+`, `-`, or `0` to zoom in, zoom out, or reset zoom.

`troupe web` prints two addresses: one for this computer and one for devices on the same network. Open the address printed by the command. If `--no-lan` is included, only this computer can connect. A phone can use the web app in its browser; troupe does not need to be installed on the phone. Each browser has its own settings, so a page can look different from the desktop window.

### Where your files live

troupe saves your characters, assets, project data, and spend records in one folder. The table below gives the default folder for each operating system.

| Operating system | Folder |
| --- | --- |
| Windows | `%LOCALAPPDATA%\troupe` |
| Linux and macOS | `~/.local/share/troupe` |

To use a different location, set `TROUPE_HOME` before starting troupe. Copy a backup while the app is closed so that related files are captured together. The folder contains private data, including provider keys. Do not upload or share it as a backup.

To check your setup, run:

```bash
troupe doctor
```

The report checks the provider key, model settings, `ffmpeg`, and the browser tool. `ffmpeg` is a separate program needed to assemble videos and take previews from scripts. The browser tool is used for some web tasks. A missing optional tool does not necessarily prevent you from making images or simple clips.

## Connect a provider

A provider is the service that generates images, video, or speech when you request them. You need an account and an API key from the provider before you can use its generation tools. For example, an image provider sends a generated image back to troupe; a speech provider returns audio.

Open **Providers** to see the accounts available on this computer. To add a key, create it on the provider's website, return to troupe, and paste it into that provider's card. Press **Save key**.

Keys are stored in `settings.toml` in the troupe folder, with permissions for the owner. The app shows only part of a saved key. It sends the key to the provider it belongs to when making a request. Do not paste keys into prompts, scripts, screenshots, or a shared troupe folder.

**OpenRouter** is the main provider for writing, images, video, and speech. Create a key on its dashboard, save it in troupe, and add credit to the account if needed. A key without credit may still be valid when tested; a paid job can then fail with an insufficient-balance error.

**BeatAPI** is an optional provider, used for some scripted clips with talking characters. Add its key if you plan to use those clips. Check its dashboard for the price of the model you select. Saving a key does not add credit to the provider account.

Press **Test providers** after saving a key. The result shows whether troupe found a usable configuration. Testing does not prove you can afford a specific generation, so also check the estimate and account balance before approving paid work.

### Choose models

The **Which model does which work** section assigns a model to each kind of work:

- **Text** writes scripts, hooks, captions, and plans.
- **Image** generates stills and powers several image-editing tools.
- **Speech** makes voiceover and narration.
- **Voice** selects a default voice for speech.
- **Video** generates clips and some talking-character footage.

A model name identifies the provider's model. To choose one, type its full name, such as `bytedance/seedance-2.0`, and press **Save** for that row. Not every model supports every setting or output type. Check the provider's model details if the menu rejects a needed option. The choices on this page are defaults; a tool's **Model** menu can select one model for that run. **Test providers** checks the connection and, where the provider reports it, the number of available models. That list can include models that need an input image or do not work for a particular task.

The models and prices available from a provider can change independently of troupe. Use the estimate in the confirmation dialog and the provider's current pricing to decide whether to proceed.

### Understand the spending limit

**Limit in dollars** sets a cap for troupe's recorded spending. It is not a deposit in your provider account. Setting it to `0` turns the limit off. The sidebar shows the running total. Check the balance on the provider's website too. Your provider sets a separate limit on how much credit you have.

Several actions can be approved before the provider reports their final charge. Set a limit that leaves room for those charges, especially when automatic work is enabled.

## Make your first image or clip

Open **Create**. The composer is the form used to describe what you want. It can make an image or a short video; scripted reels and longer productions use their own tools.

1. Select **Image** or **Video**.
2. Describe the subject, setting, and style. For example: “A close portrait of a woman in warm evening light, a light breeze moving her hair, shallow background blur.” If you want a particular camera look, describe it too.
3. Leave **Options** at **Auto** if you do not have a preferred lighting, camera move, or style.
4. Select the model and settings. Video settings include resolution, aspect ratio, and length; image settings include the number of images and resolution.
5. Press **Generate image** or **Generate video**.

The estimate appears beside the Generate button. After you press it, a dialog explains what will run and shows the cost. Review it and press **Approve & run**. If you decline, the request is recorded and nothing is generated. Estimated costs are not a promise that the provider will charge exactly that amount.

Generated images appear in the dialog and in **Generations**. Video generation can take longer. You can continue using troupe after submitting a video; the task indicator shows its progress. If troupe cannot refresh a video's status, it can still show the run as waiting for the provider. Check the job later using the same ID rather than generating the video again.

### Add reference photos

A reference photo is a source image you want the generation to follow. You can drag an image onto the composer or use the paperclip button. The files are saved in **Assets** and appear as thumbnails; use the × on a thumbnail to remove it from that prompt. A reference adds source information to the request, but it does not guarantee that the result will look exactly alike.

## Use the Assets library

**Assets** is the shared library for files you want to use in multiple tools. Upload a photo, video, or audio file to make it available without pasting its local path every time.

1. Open **Assets** and press **Upload files**. Choose supported media files. The picker accepts common image, video, and audio formats such as PNG, JPEG, WebP, MP4, and MP3.
2. Edit a file's title or add tags to help find it. Use the search field to find files by name, tag, or kind.
3. Use the file from a tool's image picker or reference-photo form. Generated files appear in **Generations**. A file that you uploaded can also be used there without making a new generation.

Deleting an uploaded asset removes its file after confirmation. **Generations** and **Assets** are different collections: making a new image adds a generation; uploading a file adds an asset.

A tool can accept a local image, a photo from the library, or a link to an image on another site. If a remote provider cannot read your local file, use the tool's upload or picker. The form will tell you if an image is missing or unsupported.

## Use characters consistently

A character, also called an element in older parts of the interface, is a named set of identity information: a handle, reference images, voice, tone, and optional brand colors. You can reuse that information in prompts, casts, and video tools.

Open **Characters** to review the characters available on this computer. The built-in packs are stored as character folders. A character saved from the app is stored as a reusable element. Pack characters can be renamed or edited in their source files; the app does not let you delete a shipped pack as if it were a personal element.

### Create a character

Press **New character**. Enter:

- **Name**: the name you will recognize in menus.
- **Handle**: the short name shown with the character, if you use one.
- **Reference photos**: clear photos of the same face from several viewpoints. Front, left and right angled views, a profile, and a smile are useful. Add files from Assets or paste one public image link per line.
- **Voice id**: the identifier for a voice available from your speech provider.
- **Tone**: a short description of how the character speaks, such as “relaxed, clear, conversational.”
- **Palette**: optional color values for brand styling.

Press **Create character**. Use **@** in the Create prompt or select the character in a cast field to give a generation its reference information.

To change a character, open its details and choose **Edit**. If you enter the name of another existing character, use a different name before saving. Removing a character from the list does not delete its generated images and videos that are saved elsewhere.

The **Identity refs** tool under **Tools** creates or updates a character from the same kinds of information. Its **Save identity** button saves the character and its reference photos. It does not train a model. Using a character as a reference does not guarantee that every generated image, voice, or likeness will match exactly.

## Make a UGC reel

A UGC reel is a short-framed video with a script, visual shots, and usually a voiceover. The **UGC Reel** tool makes these pieces from a brief.

1. Select the **Character** who appears in the reel.
2. Enter the **Product or topic** and a short **Brief** describing the audience, message, and manner.
3. Choose the **Platform** (TikTok, Reels, or Shorts), the **Duration**, and whether you want generated video clips or image stills.
4. Press **Produce reel** and approve the paid work.

troupe writes the script, generates the chosen visual elements, prepares the voiceover where requested, and drafts a caption. A long reel can contain several shots. Review the script and clips before rendering.

Press **Render reel** to combine the visual shots and available audio into an MP4. If a clip is not ready, wait for it before rendering. Rendering does not start another generation for assets that are already available.

When the reel is ready, you can download the MP4 and copy the caption separately. A download requires a rendered video, not just a script or a visual preview. If the download option is missing, open the reel and check whether the final video was produced. **Share** copies the caption when a file or download is not available.

### Publish after rendering

Publishing is separate from generating. It requires a connected account and the platform access described in [Social accounts and publishing](social.md). Open **Social accounts** and choose TikTok, YouTube, or Instagram. Enter a label if you want to tell several accounts apart, then follow the card's steps to provide the account's access token. Save secrets only in the account form or your secure local configuration; do not include them in a reel caption.

TikTok and YouTube can upload directly from a local file when their credentials allow it. Instagram video publishing needs a public link to the file, because its publishing service must be able to download it. A link to a file on this computer will not work for Instagram.

Press **Publish** from a reel or asset, select the connected account or accounts, and review the destination before approving. You can choose a scheduled time in the publish form. **Posts** keeps the scheduled and completed items so you can see what remains to be sent. Default privacy depends on the platform and your account. Check the visibility options before marking a clip public.

The disclosure setting adds the `#ai-generated` label to the caption text. It is not a separate disclosure switch provided to every social platform. You are still responsible for following that platform's disclosure requirements, including requirements outside troupe.

## Use the other studios

### Marketing, Ad variants, and Faceless

- **Marketing** makes an ad reel from a product description and a chosen opening style. Use **Create ad reel** to start.
- **Ad variants** makes several versions from the same product brief. Each version uses a different opening hook so that you can compare them before choosing one to render or publish.
- **Faceless** makes a narrated video without an on-camera presenter. Enter a topic and brief, then build the narration, visuals, and final render.

These tools make different pieces of a production. Producing the script does not automatically publish it. Check that the visual shots and audio are ready before rendering the final clip.

### Edit, restyle, and upscale photos

Image tools use an edit model to make changes. They do not provide a brush, selection mask, or layered editor. Tell the model what to keep and what to change.

| Tool | Work that it can do | What to check |
| --- | --- | --- |
| **Edit image** | Change the background or specific elements according to a written instruction | Keep identity, pose, lighting, and details that should stay the same in the instruction |
| **Upscale** | Request a larger image, with 2K or 4K output options | The source must have useful detail; scaling up can make blur or mistakes more visible |
| **Face swap** | Put a supplied face onto another image | Use clear faces from suitable viewpoints, and check that you have permission to edit and use the image and likeness |
| **Angles** | Generate different viewpoints of a subject from a reference | Compare faces, clothing, and objects between views; not every model preserves them |
| **Effects** | Apply a named visual look from a written prompt | Review whether the effect preserves the product or person |
| **Mixed media** | Remix an image with a described texture or style | Check that the result still shows the subject clearly |
| **Remove background** | Request a transparent background | Inspect edges and confirm that the output has transparency where needed |

These results depend on the model and on the instruction. A result may need another attempt. A retry creates another generation and may cost money. Check the result before choosing to try again.

**Audio** makes a spoken voice clip from text. It does not produce music or sound effects. For voiceover, enter the text, use the available model and default voice, then press **Generate speech** and approve the request. Play the result before using it in a reel. To use a different voice, change the speech voice setting in **Providers**.

## Build scripted clips

**Scripts & clips** is the tool for a more detailed sequence. A script is divided into short sections called beats. A beat describes a point in the video, the visual to show, and optionally a line to say or text to place over it. The studio keeps the character, voice, visual, and timing information together.

Choose **Render preview** to make a local preview from the character's photos. A preview helps you review the sequence without paying a generation provider. It may use placeholder or still visuals in place of generated footage, so its appearance can differ from a live render.

A **live render** can generate the visuals and speech that are missing. It asks for approval before using a paid provider. After rendering, check the timing and each visual. Some checks produce a failed quality report even when a video file exists. A failed check is not finished work: open the report, fix the described problem, and render again.

Previously generated files can be reused. Re-rendering after a quality check failure should not mean paying again for the same assets. Check what the render result says was newly generated or reused. Cost records are saved in the local troupe folder; use **Spend** in the app or the CLI to review them.

## Work with hook formats

A hook is the opening line or visual that gives the viewer a reason to keep watching. **Hook formats** provides fill-in-the-blank structures for writing those openings.

1. Open a format and replace the bracketed slots with your product, subject, or opinion.
2. Try a different format if the first does not fit. The same idea can sound very different with a comparison, a story, or a question.
3. Use **Recommend** to describe what you are making and get suggestions. Recommendations are suggestions for a first draft, not a promise of performance.
4. Use **Add format** to save your own structure. Use an unmistakable bracket for every blank, for example “[product]” and “[problem]”.

The reach figures shown with some formats come from the sample used when the format was collected. They are not measured results for your video, and they do not predict what your audience will watch.

## Plan a project or series

A **project** organizes a larger production. A single campaign might have one or more episodes. A series or microdrama can use the same project structure for several episodes. An episode contains scenes, and each scene contains one or more shots. A shot is one visual to generate or edit. Dialogue can be included at scene level.

1. Open **Projects** and press **New project**.
2. Choose a title, a kind such as **UGC**, **Series**, or **Microdrama**, and enter a brief. Include the audience, tone, and what happens. The brief is the main input used to plan the story.
3. Open the project. The **What is next** panel shows the next available step.
4. Choose **Plan the series** to create episodes, scenes, and shots. Review the outline before spending on visuals and speech.
5. Choose **Produce & render** for an episode, or **Render episode** when its pieces already exist. Use the overflow menu for **Produce all** on a phone and the desktop **Produce all** button when offered.

Planning another series adds a new set of episodes. It does not replace the previous set. Cancelling a plan leaves its structure out of your project; later changes may still require a review of what already exists. Producing visuals does not publish the episode.

Deleting a project removes its episodes, scenes, and shots from the project. Generated files that were saved separately stay available. The app asks for confirmation before deleting a project.

## Run a project on a schedule

Automation is optional. It lets troupe choose the next task from the project's current state and work on that project without you sending a new prompt each time. The project reports a run's error when it fails. Review **Approvals** to see requests that still need a decision.

Open a project and find **Automation**. Enter a schedule, choose a mode and limits, then press **Turn on automation**. A schedule can be a fixed interval, a daily time, or named weekdays. For example, `daily 09:00` means 09:00 in the troupe server's local time, not the time on a phone connected from another time zone. Keep troupe running for scheduled work; closing the app stops the background checker.

There are two modes:

- **Stop at a plan for my approval** is the safer choice. When work is due, troupe prepares the plan and waits. Review **Approvals**, then approve or decline it. An older unapproved plan for the same automation can be replaced by a newer plan.
- **Director goes ahead within limits** spends without waiting for you to review each piece of work. It requires a positive budget. The automation can use only the smaller of its own budget and the per-day limit shown in the app. The general spending cap also applies.

Set **Max runs per day**, **Budget**, and **Pause after failures** to values you can afford to lose. If a run is already in progress, a due run waits. Repeated failures can pause the automation. Publishing is never enabled by choosing this mode: it still requires its own approval.

See [Automation](automation.md) for exact limits and how future runs skip work that is already finished.

## Review approvals and track work

Paid generation, publishing, and destructive actions ask for review before they run. Open the **Approvals** button at the top of the app or use **Review** in the task indicator. The dialog lists the proposed steps and the estimate. **Approve & run** starts that request; **Cancel** declines it. Approving does not make the provider's final charge known in advance.

A connection from an AI agent uses the same boundary. An agent can ask troupe to perform a task, but a person must approve paid or destructive work. Approval tokens are intended for one request. Do not give a person's approval token to an agent or assume that approving one script approves later changes.

You can leave a generation screen while a local render or remote job is still active. The task indicator shows work while troupe is tracking it and can bring you back to its result. A remote job can later fail for reasons outside troupe, such as a provider error or insufficient credit. If a video remains pending after the indicator disappears, ask the CLI to check its job ID with `troupe call media.job job_id=<job-id>`. That command checks the existing job; it does not start another generation.

## Find generated files and favorites

**Generations** collects generated and rendered work, including images, videos, audio, and clips. Filter by type, search by prompt or model, and switch between grid and list. Open a generation to play or view it, read its details, download a file, or use its available actions.

**Favorites** is a subset of Generations marked with a star. Removing a favorite from that list does not delete the file. Use the generation's details or overflow menu for its other actions. The more-options button opens actions for a single item; it does not select all the items in the library.

## Connect troupe with an agent

You can use troupe from its graphical interface, its command line, or an agent that supports the Model Context Protocol (MCP). MCP is a connection format for agents and other applications. It does not change troupe's spending rules.

To start an MCP connection over standard input and output, run:

```bash
troupe mcp
```

Your agent can inspect what troupe can do and prepare a request. Paid and destructive requests still need a person's approval. See [MCP and agents](mcp.md) to configure a connection and [Skills](skills.md) to install reusable instructions for an agent. Review a skill before installing it, just as you would check a script before running it.

## Use commands when you want more control

The app does not cover every command-line operation. These commands are useful when you already know the name of a setting, project, or operation.

| Command | What it does |
| --- | --- |
| `troupe web` | Start the web app. `--no-lan` limits access to this computer. |
| `troupe app` | Open the desktop app. |
| `troupe doctor` | Check the local setup and print the results. |
| `troupe capabilities` | List the operations troupe can perform. |
| `troupe describe media.image` | Show the inputs for one operation. |
| `troupe call project.list` | List projects without making changes. |
| `troupe ledger` | Review recorded spending. |
| `troupe --help` | Show the top-level command help. |

Some operations spend money or change stored data. Inspect their inputs before using `troupe call` with them. The CLI does not ask for an approval interactively by default. A person can authorize a specific command by adding `--yes`; that flag permits the request in that command, so do not put it in an automated script that runs without a person reviewing what will happen.

The [command and capability reference](reference.md) lists settings, environment variables, operation names, and arguments.

## Track spending and estimates

troupe records the estimated cost before paid work and records the provider's reported charge when available. The **Spend** page and `troupe ledger` show those records. The provider's billing page remains the authority for the amount you actually owe. Repeated local renders and previews may have no provider charge; uploading and generating new material can have one.

An example of how a small set of work can be distributed across categories:

```chart
{"title":"Example monthly costs (illustrative only)","unit":"$","labels":["Text","Images","Video","Speech"],"values":[2,18,42,6],"caption":"Illustrative figures, not a quote or a typical bill. Video generation usually costs more per finished clip than a written draft."}
```

The three checks in troupe do different things. A **dry run** in the command line shows intended steps. A local **preview** in Scripts & clips uses the character's photos instead of paid generation. **Test providers** checks the configuration. Test providers does not make a paid generation; check the instructions for a command before adding any flag that permits spending.

## When something does not work

### The provider test fails or a generation cannot start

Check that the key was copied from the correct provider account and saved on the correct card. Check the provider's balance and whether the selected model is available to that account. If the provider's service is down, troupe can show a server or network error; retrying immediately may produce the same result.

### A client says it cannot open troupe

If a phone cannot open the web address, use the address printed by `troupe web` rather than another device's localhost address. The phone must be on the same reachable network or private connection. If you start with `--no-lan`, only this computer is allowed to connect.

### An image or character looks different

An identity reference helps a model keep the subject recognizable, but it is not a copy. For better results, attach clear photos of the same subject, describe what must stay the same, and check the generated result. Bright lighting, a face turned away, a costume mismatch, or conflicting instructions can produce drift. If the provider rejected a reference or link, check that the file or page is accessible to it.

### A video is still processing

A submitted job is not necessarily a finished render. Use the status shown in the task indicator or run details. If troupe reports that a run is still waiting for a video provider, checking the same job later does not create another paid generation. If the provider reports a failure, retrying may create a new job and charge again.

Look for the job or run ID in the details and keep it when contacting support. Do not send a provider key, password, or unredacted publishing token along with the ID.

### A reel has a quality failure or an empty output

A quality check can find an unsuitable shot, missing audio, or a timing problem even when the render process finished. Read the checks in the result and the local quality report. Fix the script or the named asset, then render again. If the message says a generated clip is still pending, wait for that clip before rendering. You can review whether the previous assets will be reused in the new run.

### An approval is waiting or no longer applies

Use **Approvals** or **Review** to find the current request. If a newer run for an automation replaced a stale plan, approve the newer request only after checking what it will do.

### The app looks out of place on a phone

Use a current mobile browser and the address supplied by troupe. Scroll the page to see content below the visible area. If the on-screen keyboard covers a field, scroll the form until the field is in view. Do not zoom out to work around a layout issue; report it if a control remains hard to reach. Reload the page if it appears stalled. A generation that is still running on the server may take time to appear after the reload.

## Related guides

- [Automation](automation.md): schedules, approvals, limits, and failure handling.
- [Projects and series](projects.md): how projects store episodes, scenes, and shots.
- [Social accounts and publishing](social.md): platform requirements, posting, and scheduling.
- [Scripted clips](mini-studio.md): character packs, beats, local previews, and quality checks.
- [Hook formats](hooks.md): fill-in structures and historical reach figures.
- [Reference](reference.md): all settings and capabilities.
- [Architecture](architecture.md): storage and enforcement details for people working on troupe itself.
