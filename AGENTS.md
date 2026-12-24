# troupe: agent rules

These rules govern every change in this repo. No exceptions without asking the user.

## Process: pstack first

Model choices per role live in `~/.agents/pstack-models.md` (budget: medium). Read it
before spawning subagents and pass the configured model and effort on every spawn.
Parallel audits run as a swarm: one subagent per lens, read-only, then one synthesis
pass that implements. Never spawn a copy of yourself to do work you can finish in one
edit. Verify with executed tests and screenshots you have viewed. State evidence,
not impressions.

## Design skills

Five skills govern all UI work. Load the ones the task touches; their rules beat
generic habits.

- `emil-design-eng`: press feedback, origin-aware popovers, transitions over
  keyframes for interruptible UI, no `scale(0)`, exact easing tokens.
- `design-taste-frontend`: one subject dominates, plain language, check the weakest
  view against a peer and fix it.
- `find-animation-opportunities`: propose motion only where the gate passes
  (frequency, purpose, speed, function). Read-only.
- `animate`: build motion with the codebase tokens. `--ease-out` is
  `cubic-bezier(0.23, 1, 0.32, 1)`. Menus 180ms. UI under 300ms.
- `mobile-native`: no hover on touch, 44px coarse targets, 16px inputs,
  `-webkit-tap-highlight-color: transparent`, `100dvh` shells, safe-area padding.
  Test on the phone over LAN, not only in emulation.

Project copies of these skills live in `.opencode/skills/`. Each starts with an
"In troupe" section. That section wins over the generic text under it.

## Hard rules

- No blue anywhere. Zinc surfaces, white primary actions, status green, amber, and
  red only. This includes comments, the desktop icon, and the guide.
- Never attribute troupe features, skills, or samples to any outside vendor or
  repository in code, docs, changelog, UI copy, comments, or commit messages.
  Built-in skills and samples are troupe's own. No origin stories.
- One primary action per card or modal. Secondary actions go in a single overflow
  menu (the `openActionMenu` pattern: trigger-anchored, keyboard navigable, focus
  returns to the trigger).
- Media cards show no filename, prompt, or metadata by default on any screen.
  Details reveal on hover or keyboard focus only, gated to devices that can hover.
- Every paid or destructive action stays approval-gated. Agents never approve
  their own calls and never connect accounts.
- No nested pill outlines. Depth comes from fill contrast, one outline per surface.
- Copy follows the technical-writing and unslop standards: short everyday words,
  active voice, one thought per sentence, no em dashes, no filler words
  (utilize, leverage, simply, easily), sentence case headings. Product UI strings
  stay plain and non-technical.
- Verify every visual change with screenshots at phone and desktop sizes. View the
  images yourself before claiming a fix.
- Tests: `cargo test --workspace --exclude troupe-app --release` must pass before a
  release. Never use live paid provider calls in tests.
