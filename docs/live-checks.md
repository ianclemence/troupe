# Live checks

Two paths compile and pass their tests but have not been run against a live provider in this build. Each needs a real OpenRouter key (and a BeatAPI key for the second). Run the command, read the result, and delete the check output afterwards.

## 1. Reference images uploaded in the app reach the model

The app turns an uploaded file into a local path (`/api/media/uploads/<id>.png`). Before calling the provider, `media.image` and `media.video` replace that path with a base64 data URL (`resolve_reference` in `troupe-media/src/caps.rs`). The unit tests cover the path resolution; the provider accepting the data URL is the part that needs a key.

Run:

```bash
export OPENROUTER_API_KEY="sk-or-..."
troupe call media.image prompt="put this book on a sunlit windowsill" references='["/api/media/uploads/<id>.png"]' aspect_ratio="1:1" resolution="1K"
```

Pass the real id printed in **Assets** (the file card's media address is `/api/media/uploads/<id>.png`). Pass `--plan` first to see the estimate. Approve the plan, then confirm the result includes an image in **Generations** that shows the book from the reference. If the provider rejects the data URL, the error names the reference field.

To check through the app instead: upload a photo in **Assets**, open **Edit image**, press **Choose image** and pick that photo, type an instruction, press **Edit image**, and approve.

## 2. An automation produces and renders an episode

`automation.tick` runs every 30 seconds inside `troupe web` or `troupe app`. The automation tests cover limits, the next-task choice and the waiting-for-approval state; a full go-mode run that generates shots through a provider needs a key.

Run:

```bash
export OPENROUTER_API_KEY="sk-or-..."
troupe project create "Automation check" --kind microdrama --brief "A baker inherits a cursed recipe."
```

Open the project in **Projects**, press **Plan the series** and approve the plan. Then open **Automation**, set the schedule to `every 6h`, choose **Director goes ahead within limits**, set **Max runs per day** to `1` and a **Budget** of `1`. Press **Turn on automation**, then **Run now**.

What to see:

- The bar at the bottom right shows the run working, then a message that the episode was produced.
- The project shows episode state `rendered` and the render appears in **Generations**.
- Press **Run now** again: it reports the daily limit reached instead of starting a second run.

If the model has no key or the key is out of credit, the run fails, the failure count goes up, and after the chosen number of failures the automation pauses itself with the error shown on its row.
