// Panel: Settings (switches and the cloud backup).
import { commands, errorText } from '../../lib/api';
import { esc } from '../../lib/format';
import { lang, locale, t } from '../../lib/i18n';
import { DEFAULT_PREFS, loadWidgetPrefs, moveTool, saveWidgetPrefs, type Tool, type WidgetPrefs } from '../../lib/widgetPrefs';
import { $, $$, data, toast, ui } from '../state';

export function renderBackup(): void {
  const el = document.querySelector('#backup');
  const B = data.B;
  if (!el || !B) return;
  const b = t.backup;
  const same = (x: string | null | undefined, y: string | null | undefined) => !!x && !!y && x.toLowerCase() === y.toLowerCase();
  const known = B.places.some((p) => same(p.path, B.dir));
  const places =
    B.places
      .map(
        (p) =>
          `<button class="place${same(p.path, B.dir) ? ' on' : ''}" data-bk-place="${esc(p.path)}" title="${esc(p.path)}"><b>${esc(p.name)}</b><span>${esc(p.path)}</span></button>`,
      )
      .join('') +
    (B.dir && !known
      ? `<button class="place on" data-bk-place="${esc(B.dir)}"><b>${b.selectedFolder}</b><span>${esc(B.dir)}</span></button>`
      : '') +
    `<button class="place" id="bkOther"><b>${b.other}</b><span>${b.otherText}</span></button>`;

  const saved = B.saved
    .map(
      (x) => `<div class="bkrow">
      <span><b>${esc(x.machine)}</b> · ${new Date(x.created).toLocaleString(locale())}</span>
      <button class="btn small" data-bk-restore="${esc(x.path)}">${b.restore}</button>
    </div>`,
    )
    .join('');

  const fromFile = `<button class="btn small" data-bk-restore="">${b.fromFile}</button>`;
  const options = B.dir
    ? `<label class="row">
          <span><b>${b.auto}</b><span class="muted">${b.autoText}</span></span>
          <input type="checkbox" class="sw" id="bkAuto"${B.auto ? ' checked' : ''}>
        </label>
        <div class="bkbtns">
          <button class="btn small primary" id="bkNow">${b.now}</button>
          ${fromFile}
          <button class="btn small ghost" id="bkOff">${b.off}</button>
          <span class="note" style="margin-left:auto">${B.last ? b.last(new Date(B.last).toLocaleString(locale())) : b.none}</span>
        </div>
        ${saved ? `<div class="bklist"><div class="note"><b>${b.here}</b></div>${saved}</div>` : ''}`
    : `<div class="bkbtns">${fromFile}</div>`;
  el.innerHTML = `<h2 class="sh">${b.title}</h2>
      <p class="note" style="margin-bottom:4px">${b.intro}</p>
      <div class="bkq">${B.dir ? b.active : b.choose}</div>
      <div class="places">${places}</div>
      ${B.places.length ? '' : `<p class="note">${b.noCloud}</p>`}
      ${options}`;
}

export async function loadBackup(): Promise<void> {
  data.B = await commands.backupGet().catch(() => null);
  renderBackup();
}

export async function backupSet(dir: string | null | undefined, auto: boolean): Promise<void> {
  try {
    data.B = await commands.backupSet(dir ?? null, auto);
  } catch (err) {
    toast(t.common.error(errorText(err)));
  }
  renderBackup();
}

const check = (sel: string, on: boolean) => {
  $<HTMLInputElement>(sel).checked = on;
};

export function render(): void {
  const S = data.S;
  if (!S) return;
  check('#autostart', S.autostart);
  check('#explorer', S.explorer);
  check('#startmenu', S.startMenu);
  check('#widget', S.widget);
  check('#notify', S.notify);
  check('#weekly', S.weekly);
  check('#tech', ui.tech);
  $('#lhotkey').textContent = S.launcherHotkey.replace('Control', 'Ctrl');
  $('#hotkey').textContent = S.hotkey.replace('Control', 'Ctrl');
  $$('#themeSeg button').forEach((b) => b.classList.toggle('on', b.dataset.v === ui.theme));
  $$('#langSeg button').forEach((b) => b.classList.toggle('on', b.dataset.v === lang()));
  renderBackup();
  renderWidgetPrefs();
}

// ---------------- floating widget options ----------------
const TOOL_NAMES: Record<Tool, string> = { claude: 'Claude', codex: 'Codex', gemini: 'Gemini' };

function renderWidgetPrefs(): void {
  const el = document.querySelector('#widgetPrefs');
  if (!el) return;
  const P = loadWidgetPrefs();
  const w = t.widget;
  const seg = (key: 'layout' | 'limits', opts: [string, string][]) =>
    `<div class="seg">${opts
      .map(([v, label]) => `<button type="button" data-wp-seg="${key}" data-v="${v}" class="${P[key] === v ? 'on' : ''}">${label}</button>`)
      .join('')}</div>`;
  const sw = (key: 'week' | 'chart' | 'today' | 'reset' | 'projects', label: string, disabled = false) =>
    `<label class="row"><span>${label}</span><input type="checkbox" class="sw" data-wp="${key}"${P[key] ? ' checked' : ''}${disabled ? ' disabled' : ''}></label>`;
  const tools = P.order
    .map(
      (tool, i) => `<div class="wp-tool">
        <label><input type="checkbox" data-wp-tool="${tool}"${P.hidden.includes(tool) ? '' : ' checked'}>
          <span class="dot" style="background:var(--${tool})"></span>${TOOL_NAMES[tool]}</label>
        <button type="button" class="icon-btn" data-wp-move="${tool}" data-dir="-1" title="${esc(w.up)}"${i === 0 ? ' disabled' : ''}>↑</button>
        <button type="button" class="icon-btn" data-wp-move="${tool}" data-dir="1" title="${esc(w.down)}"${i === P.order.length - 1 ? ' disabled' : ''}>↓</button>
      </div>`,
    )
    .join('');
  el.innerHTML = `<h2 class="sh">${w.customize}</h2>
    <p class="muted wp-sub">${w.customizeSub}</p>
    <div class="row"><span>${w.layout}</span>${seg('layout', [
      ['columns', w.layoutColumns],
      ['rows', w.layoutRows],
    ])}</div>
    <div class="row wp-tools-row"><span>${w.tools}</span><div class="wp-tools">${tools}</div></div>
    <div class="row"><span>${w.limits}</span>${seg('limits', [
      ['bars', w.limitsBars],
      ['text', w.limitsText],
      ['off', w.limitsOff],
    ])}</div>
    ${sw('week', w.optWeek, P.limits === 'off')}
    ${sw('chart', w.optChart)}
    ${sw('today', w.optToday)}
    ${sw('reset', w.optReset)}
    ${sw('projects', w.optProjects)}
    <div class="row"><span></span><button type="button" class="btn small" data-wp-defaults>${w.defaults}</button></div>`;
}

function setWidgetPrefs(p: WidgetPrefs): void {
  saveWidgetPrefs(p);
  renderWidgetPrefs();
}

// Own listeners: they run before the panel's document-level ones and stop there.
const wpEl = document.querySelector('#widgetPrefs');
wpEl?.addEventListener('click', (e) => {
  const b = (e.target as Element).closest<HTMLButtonElement>('button');
  if (!b) return;
  e.stopPropagation();
  const ds = b.dataset;
  const P = loadWidgetPrefs();
  if (ds.wpSeg === 'layout') setWidgetPrefs({ ...P, layout: ds.v === 'rows' ? 'rows' : 'columns' });
  else if (ds.wpSeg === 'limits') setWidgetPrefs({ ...P, limits: ds.v === 'text' || ds.v === 'off' ? ds.v : 'bars' });
  else if (ds.wpMove) setWidgetPrefs(moveTool(P, ds.wpMove as Tool, ds.dir === '-1' ? -1 : 1));
  else if (ds.wpDefaults !== undefined) setWidgetPrefs({ ...DEFAULT_PREFS, order: [...DEFAULT_PREFS.order] });
});
wpEl?.addEventListener('change', (e) => {
  const inp = e.target as HTMLInputElement;
  e.stopPropagation();
  const P = loadWidgetPrefs();
  const key = inp.dataset.wp;
  if (key === 'week' || key === 'chart' || key === 'today' || key === 'reset' || key === 'projects') {
    setWidgetPrefs({ ...P, [key]: inp.checked });
  } else if (inp.dataset.wpTool) {
    const tool = inp.dataset.wpTool as Tool;
    const hidden = P.hidden.filter((x) => x !== tool);
    if (!inp.checked) hidden.push(tool);
    setWidgetPrefs({ ...P, hidden });
  }
});
