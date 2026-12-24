// Panel: Settings (switches and the cloud backup).
import { commands, errorText } from '../../lib/api';
import { esc } from '../../lib/format';
import { lang, locale, t } from '../../lib/i18n';
import { pickerHtml } from '../../lib/picker';
import {
  DEFAULT_PREFS,
  loadWidgetPrefs,
  moveTool,
  saveWidgetPrefs,
  WIDGET_PREFS_KEY,
  withWidth,
  type Tool,
  type WidgetPrefs,
} from '../../lib/widgetPrefs';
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
  check('#nagents', S.notifyAgents);
  check('#nprojects', S.notifyProjects);
  check('#tech', ui.tech);
  check('#updates', S.updates);
  $('#version').innerHTML =
    `${t.update.version(esc(S.version))}<span class="muted">${S.update ? t.update.newer(esc(S.update.version)) : S.updateChecked ? t.update.latest : ''}</span>`;
  $('#qhotkey').textContent = S.quickHotkey.replace('Control', 'Ctrl');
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
  const width = P.widths[P.layout];
  const seg = (key: 'layout' | 'limits', opts: [string, string][]) =>
    `<div class="seg">${opts
      .map(([v, label]) => `<button type="button" data-wp-seg="${key}" data-v="${v}" class="${P[key] === v ? 'on' : ''}">${label}</button>`)
      .join('')}</div>`;
  const sw = (key: 'week' | 'chart' | 'today' | 'reset' | 'projects' | 'chat', label: string, disabled = false) =>
    `<label class="wp-sw"><span>${label}</span><input type="checkbox" class="sw" data-wp="${key}"${P[key] ? ' checked' : ''}${disabled ? ' disabled' : ''}></label>`;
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
  const S = data.S;
  const acctTools = (['claude', 'codex'] as const).filter((k) => (S?.providers[k].profiles.length ?? 0) > 1);
  const acctPickers = acctTools.length
    ? `<div class="row wp-tools-row"><span>${w.accountsRow}</span><div class="wp-accts">${acctTools
        .map((tool) => {
          const profiles = S?.providers[tool].profiles ?? [];
          const cur = P.accounts[tool] ?? '__auto__';
          return pickerHtml({
            value: cur,
            tag: TOOL_NAMES[tool],
            attrs: `data-wp-acct="${tool}"`,
            options: [
              { v: '__auto__', label: w.accountAuto },
              ...profiles.map((p) => ({ v: p.id, label: p.label, hint: p.email || undefined })),
            ],
          });
        })
        .join('')}</div></div>`
    : '';
  el.innerHTML = `<div class="wp-head"><h2 class="sh">${w.customize}</h2><button type="button" class="btn small ghost" data-wp-defaults>${w.defaults}</button></div>
    <p class="muted wp-sub">${w.customizeSub}</p>
    <div class="row"><span>${w.layout}</span>${seg('layout', [
      ['columns', w.layoutColumns],
      ['rows', w.layoutRows],
    ])}</div>
    <div class="row"><span>${w.width}</span><span class="wp-op">${width ? `<b>${width} px</b>` : ''}<button type="button" class="btn small" data-wp-auto${width ? '' : ' disabled'}>${w.widthAuto}</button></span></div>
    <div class="row wp-tools-row"><span>${w.tools}</span><div class="wp-tools">${tools}</div></div>
    ${acctPickers}
    <div class="row"><span>${w.limits}</span>${seg('limits', [
      ['bars', w.limitsBars],
      ['text', w.limitsText],
      ['off', w.limitsOff],
    ])}</div>
    <div class="row"><span>${w.opacity}</span><span class="wp-op"><input type="range" id="wpOpacity" min="25" max="100" step="5" value="${Math.round(P.opacity * 100)}"><b id="wpOpVal">${Math.round(P.opacity * 100)} %</b></span></div>
    <div class="wp-toggles">
      ${sw('week', w.optWeek, P.limits === 'off')}
      ${sw('chart', w.optChart)}
      ${sw('today', w.optToday)}
      ${sw('reset', w.optReset)}
      ${sw('projects', w.optProjects)}
      ${sw('chat', w.optChat)}
    </div>`;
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
  else if (ds.wpAuto !== undefined) setWidgetPrefs(withWidth(P));
  else if (ds.wpMove) setWidgetPrefs(moveTool(P, ds.wpMove as Tool, ds.dir === '-1' ? -1 : 1));
  else if (ds.wpDefaults !== undefined) {
    setWidgetPrefs({ ...DEFAULT_PREFS, order: [...DEFAULT_PREFS.order], accounts: {}, widths: {} });
    void commands.widgetAccountsSet({});
  }
});
// The widget changes them too: its width and the account it shows.
window.addEventListener('storage', (e) => {
  if (e.key === WIDGET_PREFS_KEY) renderWidgetPrefs();
});
wpEl?.addEventListener('pick', (e) => {
  const p = e.target as HTMLElement;
  const tool = p.dataset.wpAcct as 'claude' | 'codex' | undefined;
  if (!tool) return;
  e.stopPropagation();
  const v = (e as CustomEvent<{ value: string }>).detail.value;
  const P = loadWidgetPrefs();
  const accounts = { ...P.accounts };
  if (v === '__auto__') Reflect.deleteProperty(accounts, tool);
  else accounts[tool] = v;
  setWidgetPrefs({ ...P, accounts });
  void commands.widgetAccountsSet(accounts);
});
wpEl?.addEventListener('input', (e) => {
  const inp = e.target as HTMLInputElement;
  if (inp.id !== 'wpOpacity') return;
  e.stopPropagation();
  const val = Math.round(Number(inp.value));
  const lbl = wpEl.querySelector('#wpOpVal');
  if (lbl) lbl.textContent = `${val} %`;
  const P = loadWidgetPrefs();
  saveWidgetPrefs({ ...P, opacity: val / 100 });
});
wpEl?.addEventListener('change', (e) => {
  const inp = e.target as HTMLInputElement;
  e.stopPropagation();
  const P = loadWidgetPrefs();
  const key = inp.dataset.wp;
  if (key === 'week' || key === 'chart' || key === 'today' || key === 'reset' || key === 'projects' || key === 'chat') {
    setWidgetPrefs({ ...P, [key]: inp.checked });
  } else if (inp.dataset.wpTool) {
    const tool = inp.dataset.wpTool as Tool;
    const hidden = P.hidden.filter((x) => x !== tool);
    if (!inp.checked) hidden.push(tool);
    setWidgetPrefs({ ...P, hidden });
  }
});
