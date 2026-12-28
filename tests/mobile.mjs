// Narrow-screen guardrails for troupe's inline web UI. Requires only Node.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';

const app = fs.readFileSync(new URL('../crates/troupe-server/web/index.html', import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const css = app.slice(app.indexOf('<style>') + 7, app.indexOf('</style>')).replace(/\/\*[\s\S]*?\*\//g, '');
const js = app.slice(app.lastIndexOf('<script>') + 8, app.lastIndexOf('</script>'));

test('the narrow layout is ordered after the desktop shell rule', () => {
  const desktop = [...css.matchAll(/\.shell\s*\{\s*grid-template-columns:\s*232px/g)].at(-1);
  const phone = css.lastIndexOf('@media (max-width: 980px)');
  assert.ok(desktop.index < phone);
  assert.match(css.slice(desktop.index), /@media \(max-width: 980px\)\s*\{\s*\.shell\s*\{\s*grid-template-columns:\s*minmax\(0,\s*1fr\)/);
  assert.match(app, /viewport-fit=cover/);
  assert.match(css, /\.main\s*\{[^}]*height:\s*100dvh/);
  assert.match(css, /\.sidebar\s*\{\s*display:\s*none/);
});

test('the phone layout uses full-width forms, cards and dialogs', () => {
  for (const declaration of [
    /\.studio\s*\{\s*grid-template-columns:\s*1fr/,
    /\.studio-form\s*\{\s*position:\s*static/,
    /\.model-row\s*\{\s*grid-template-columns:\s*1fr/,
    /\.model-foot\s*\{\s*grid-template-columns:\s*1fr/,
    /\.grid\.g2\s*\{\s*grid-template-columns:\s*1fr/,
    /\.hook-grid\s*\{\s*grid-template-columns:\s*(?:1fr|minmax\(0,\s*1fr\))/,
    /\.hook-tpl\s*\{[^}]*overflow-wrap:\s*anywhere/,
    /\.elem-card\s*\{[^}]*min-width:\s*0/,
    /\.elem-cover\s*\{\s*aspect-ratio:\s*1/,
    /\.proj-next-body\s*\{\s*min-width:\s*0/,
    /\.modal-back\s*\{\s*display:\s*inline-grid/,
    /\.ws-action \.lbl\s*\{[^}]*white-space:\s*normal/,
  ]) assert.match(css, declaration);
});

test('mobile actions and touch fields stay reachable and readable', () => {
  const narrow = css.slice(css.indexOf('@media (max-width: 980px)'));
  assert.match(narrow, /\.shell\s*\{\s*grid-template-columns:\s*minmax\(0,\s*1fr\)/);
  assert.match(narrow, /\.proj-next-act > \.btn\.proj-next-menu\s*\{\s*display:\s*inline-grid/);
  assert.match(narrow, /\.proj-next-buttons > \.proj-next-desktop\s*\{\s*display:\s*none/);
  assert.match(css, /@media \(pointer: coarse\)[\s\S]*input\.input[^}]*font-size:\s*16px/);
  assert.match(css, /@media \(pointer: coarse\)[\s\S]*\.ref-x,\s*\.attach-x\s*\{\s*width:\s*44px;\s*height:\s*44px/);
  assert.match(css, /@media \(max-width: 980px\)[\s\S]*\.modal\s*\{[^}]*calc\(100dvh - max\(10px/);
  assert.match(js, /projectNextMenu[\s\S]*label: 'Produce all'/);
  assert.match(js, /sheet\.inert = false/);
  assert.match(js, /entry\.previousFocus[\s\S]*entry\.previousFocus\.getClientRects\(\)\.length/);
  assert.match(js, /loadRun !== socialLoadRun/);
  assert.doesNotMatch(app, /qa-script-ready|__nativeProbe|data-qa/);
});
