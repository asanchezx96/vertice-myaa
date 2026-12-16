// Panel: Settings (switches and the cloud backup).
import { commands, errorText } from '../../lib/api';
import { esc } from '../../lib/format';
import { lang, locale, t } from '../../lib/i18n';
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
}
