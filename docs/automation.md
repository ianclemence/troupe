# Automation

Automation keeps a project moving on a schedule. Turn it on for a project, choose a schedule and a mode, and the production team works out what the project needs next and does it.

## What a run does

Each time the clock reaches the next run, the director reads the project and picks the next piece of work:

| Project state | Next task | What runs |
| --- | --- | --- |
| No episodes yet | `plan` | `production.plan`: the writing model outlines episodes, scenes and shots from the brief |
| An episode is `planned` (or `producing`) | `produce` | `production.produce` for that episode: shots and dialogue, then render |
| An episode is `produced` but not `rendered` | `produce` | `production.produce` renders it (the episode is already produced) |
| Every episode is `rendered` | `next_episode` | `production.produce` with no episode: the team continues the series |

The director does not spend anything to decide. The estimate in the run's metadata counts the shots and dialogue the next task will generate.

## Modes

- **`plan_first`** (the default). The order for the next piece of work is queued as a `production.produce` approval. The run stops in `waiting_for_approval` with a token; you press **Review** on the bar at the bottom right, check the plan and approve it. Nothing is spent before you approve. There is one waiting plan per automation: when the next run is due and the old plan was never approved, the old token is marked `superseded` and a fresh plan replaces it, so approvals never pile up for work the director has moved past.
- **`go`**. The director runs `production.produce` at once and reports what it produced. It spends without anyone in the loop, so `go` requires a positive `budget_usd` and also has a hard ceiling: one automation spends at most `min(budget_usd, $2.00)` of its own runs per UTC day. Every limit below still applies. Publishing is never automatic: `studio.publish` stays human-only and must be approved on its own.

```mermaid
flowchart TD
  DUE[Schedule due] --> PREV{Previous run still going?}
  PREV -->|yes| SKIP[Skip] 
  PREV -->|no| LIM{Daily limit / budget / failures OK?}
  LIM -->|no| SKIP
  LIM -->|yes| PLAN[Director picks next task]
  PLAN --> MODE{Mode}
  MODE -->|plan_first| WAIT[Plan waits for approval]
  MODE -->|go| RUN[Produce + render]
  RUN --> OK{Within budget?}
  OK -->|yes| DONE[Recorded + reported]
  OK -->|no| PAUSE[Next run skipped by budget limit]
```

## Limits

The director checks four limits before anything starts. Each limit check is skipped only when `automation.run_now` is called with `respect_limits: false`.

1. **One run at a time.** A run never starts while the last run automation started is still `active`, `video_pending`, `planning` or `producing`. A run waiting for your approval does not block the next one.
2. **Runs per day.** At most `max_runs_per_day` runs start per day (default 3, at most 50). Only runs whose mode is `automation:<id>` count, so your own manual runs do not use the allowance.
3. **Budget.** The next estimate plus recorded spend must fit the automation's `budget_usd`, or the settings budget cap when the automation has none. A per-automation `budget_usd` counts only that automation's own runs (`automation:<id>`); the settings cap always counts all spend. Otherwise the run is skipped and says why. In `go` mode the automation's own spend since midnight UTC must also stay within `min(budget_usd, $2.00)`.
4. **Failures.** A failed run marks that run `failed` with the error on it and increments the failure count. At `max_failures` (default 2, at most 20) consecutive failures the automation is paused in the same tick that recorded the failure and shows the error on its row, rather than waiting for the next one. A successful run resets the count.

## Schedules

The same compact grammar as devd:

| Schedule | Meaning |
| --- | --- |
| `every 30m`, `every 6h`, `every 2d` | Every interval. Shortest is 5 minutes. |
| `daily 09:00` | Every day at that local time. |
| `weekdays 09:00`, `weekends 10:30` | Monday to Friday, or Saturday and Sunday. |
| `mon,wed,fri 18:00` | The named days at that time. |

A paused automation does not fire. Resuming recomputes the next run from the current time so it does not start a stale occurrence. An automation paused and resumed does not double-fire if the server was down when a run was due: the next run is computed from when it resumes.

## Capabilities

All are in the `automation` group. The first four are `Write` and agent-safe; `automation.tick` is `Exec` and runs without approval. None of these spends money; spending happens only inside a `plan_first` approval or a `go` run, under the limits.

| Capability | What it does |
| --- | --- |
| `automation.add` | Turn automation on for a project: `project`, `spec`, optional `mode`, `max_runs_per_day`, `budget_usd`, `max_failures`, `visual_mode` (`video` or `image`), `paused`. |
| `automation.list` | List automations, optionally for one `project`. |
| `automation.update` | Change name, schedule, mode or limits. Recomputes the next run. |
| `automation.enable` | Pause or resume. Resuming resets the failure count. |
| `automation.remove` | Delete an automation. Its runs and pending approvals are kept. |
| `automation.run_now` | Run one automation immediately. The limits apply unless `respect_limits` is `false`. |
| `automation.tick` | Run every due automation. The server calls this every 30 seconds while `troupe web` or `troupe app` is running; agents may call it too. |

## The tick

`troupe web` and `troupe app` start a thread in the server process that dispatches `automation.tick` every 30 seconds through the registry. The CLI has no background loop; run `troupe call automation.tick` from cron or a systemd timer if you want automation without the app open.

## Example

```bash
troupe call automation.add project=<project-id> spec="every 6h" mode=go max_runs_per_day=1 budget_usd=2
troupe call automation.run_now id=<automation-id>
```

Or in the app: open the project, find **Automation**, set the schedule and limits, press **Turn on automation**, then **Run now**. A go-mode run has not been checked against a live provider yet; to try it, plan the series first so an episode exists, then run now and watch the bar at the bottom right.
