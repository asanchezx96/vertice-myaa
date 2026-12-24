// Panel: navigation, sub-tabs, events and the calls to the backend.
import '../../styles/tokens.css';
import '../../styles/layout.css';
import '../../styles/components.css';
import '../../styles/views.css';

import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  commands,
  errorText,
  events,
  folderCall,
  foldersCheck,
  onState as listenState,
  type AppState,
  type DiagItem,
  type FolderResult,
} from '../lib/api';
import { loadCats, setProjectCategory } from '../lib/categories';
import { baseName, esc, time } from '../lib/format';
import { apply as applyTexts, lang, locale, setLang, t } from '../lib/i18n';
import { initPickers, pickerHtml, type PickEvent } from '../lib/picker';
import { setTable } from '../lib/pricing';
import {
  $,
  $$,
  NAMES,
  applyTheme,
  data,
  dialog,
  field,
  fixLabel,
  isView,
  toast,
  ui,
  viewSubtitle,
  viewTitle,
  type Tool,
  type ViewName,
} from './state';
import * as accounts from './views/accounts';
import * as agents from './views/agents';
import * as alerts from './views/alerts';
import * as chatSettings from './views/chat';
import * as folders from './views/folders';
import * as settings from './views/settings';
import * as summary from './views/summary';
import * as usage from './views/usage';

function setSubtab(group: string | undefined, tab: string | undefined): void {
  if (!group || !tab) return;
  // "By model" is only there with the technical details on.
  if (group === 'usage' && tab === 'models' && !ui.tech) tab = 'overview';
  // Migrate old "list" accounts subtab to "claude"
  if (group === 'accounts' && tab === 'list') tab = 'claude';
  ui.subtabs[group] = tab;
  localStorage.setItem(`subtab:${group}`, tab);
  $$(`[data-tabgroup="${group}"] .subtab`).forEach((b) => b.classList.toggle('on', b.dataset.subtab === tab));
  $$(`[data-subpane^="${group}:"]`).forEach((p) => p.classList.toggle('on', p.dataset.subpane === `${group}:${tab}`));
}

function showView(v: string | undefined, goSubtab?: string): void {
  ui.view = isView(v) ? v : 'summary';
  localStorage.setItem('view', ui.view);
  $$('.side-btn').forEach((b) => b.classList.toggle('on', b.dataset.view === ui.view));
  $$('.view').forEach((s) => s.classList.toggle('on', s.dataset.view === ui.view));
  $('#title').textContent = viewTitle(ui.view);
  $('#subtitle').textContent = viewSubtitle(ui.view);
  $('#range').hidden = $('#metric').hidden = ui.view !== 'usage';

  if (goSubtab?.includes(':')) {
    const [g, tab] = goSubtab.split(':');
    setSubtab(g, tab);
  } else if (ui.subtabs[ui.view]) {
    setSubtab(ui.view, ui.subtabs[ui.view]);
  }

  void reloadFolders();
  if (ui.view === 'folders') void loadFolderExtras();
  if (ui.view === 'settings') {
    void settings.loadBackup();
    chatSettings.load();
  }
  // The conversations are read and drawn only while their view is open.
  if (ui.view === 'agents') agents.start();
  else agents.stop();
  render();
}

const VIEW_RENDER: Record<ViewName, () => void> = {
  summary: summary.render,
  usage: usage.render,
  agents: agents.render,
  accounts: accounts.render,
  folders: folders.render,
  alerts: alerts.render,
  settings: settings.render,
};

function render(): void {
  const S = data.S;
  if (!S) return;
  $('#updated').textContent = S.lastScanAt ? t.top.updated(time(S.lastScanAt)) : t.top.readingHistory;
  $$('#langSeg button').forEach((x) => x.classList.toggle('on', x.dataset.v === lang()));
  renderUpdate();
  summary.updateSidebarStatus();
  alerts.updateBadge();
  VIEW_RENDER[ui.view]();
}

async function loadFolderExtras(): Promise<void> {
  const [sg, git, mem] = await Promise.all([
    commands.foldersSuggest().catch(() => []),
    commands.foldersGit().catch(() => ({})),
    commands.foldersMemory().catch(() => ({})),
  ]);
  data.SG = sg;
  data.GIT = git;
  data.MEM = mem;
  folders.render();
}

async function reloadFolders(): Promise<void> {
  const state = await commands.foldersGet().catch(() => null);
  if (!state) return;
  data.F = state;
  if (ui.view === 'folders') folders.render();
  else if (ui.view === 'summary' || ui.view === 'accounts') render();
  else if (ui.view === 'settings') chatSettings.render(); // its list of accounts
}

/** Runs a folder change and repaints the projects; `okMsg` is shown when it worked. */
async function folderDo<T>(p: Promise<FolderResult<T>>, okMsg?: string | ((result: T) => string)): Promise<FolderResult<T>> {
  const r = await p;
  if (r.state) data.F = r.state;
  if (!r.ok) toast(t.common.error(r.error));
  else if (okMsg) toast(typeof okMsg === 'function' ? okMsg(r.result) : okMsg);
  folders.render();
  return r;
}

/** Runs an account change and repaints with the new state. */
async function accountDo<T>(p: Promise<FolderResult<T>>, okMsg?: string): Promise<void> {
  const r = await p;
  if (r.state) data.F = r.state;
  if (!r.ok) toast(t.common.error(r.error));
  else if (okMsg) toast(okMsg);
  data.S = await commands.stateGet();
  render();
}

const buttons = (...html: string[]) => `<div class="btns">${html.join('')}</div>`;
const cancelBtn = (extra = '') => `<button class="btn" value="cancel"${extra}>${t.common.cancel}</button>`;
const okBtn = (label: string, value = 'ok') => `<button class="btn primary" value="${value}">${label}</button>`;
const closeOnly = () => buttons(`<button class="btn primary" value="cancel">${t.common.close}</button>`);

const DIAG_ICON: Record<DiagItem['level'], string> = { ok: '✓', info: 'ℹ', warn: '⚠', error: '✕' };

/** Reads again which programs are there, for the start guide. */
async function loadPrograms(): Promise<void> {
  data.P = await commands.programsCheck().catch(() => []);
  if (ui.view === 'summary') render();
}

/** Does what a "fix" button says: true if it is done, false if it goes on in another window. */
async function fix(action: string): Promise<boolean> {
  const d = t.dialogs;
  try {
    if (action.startsWith('extension-')) {
      await commands.extensionInstall();
      toast(d.extensionInstalled);
      return true;
    }
    if (action === 'windows-vars') await commands.windowsVarsOpen();
    else {
      await commands.programGet(action.replace('get-', ''));
      toast(d.getting);
    }
  } catch (err) {
    toast(t.common.error(errorText(err)));
  }
  return false;
}

/** The notice of a newer version, until it is put off. */
function renderUpdate(): void {
  const S = data.S;
  const el = $('#update');
  const u = S?.updates ? S.update : null;
  el.hidden = !u || localStorage.getItem('updateLater') === u.version;
  if (!S || !u || el.hidden) return;
  const w = t.update;
  el.innerHTML = `<b>${esc(w.available(u.version))}</b><span class="muted">${esc(w.have(S.version))}</span>
    <button class="btn small primary" data-update-see="${esc(u.url)}">${w.see} ↗</button>
    <button class="btn small ghost" data-update-later="${esc(u.version)}">${w.later}</button>`;
}

async function runDiagnostics(b: HTMLButtonElement): Promise<void> {
  const d = t.dialogs;
  b.disabled = true;
  b.textContent = d.checking;
  await showDiagnostics();
  b.disabled = false;
  b.textContent = d.checkNow;
}

/** Runs the check and shows it in the dialog (again, if it is already open). */
async function showDiagnostics(): Promise<void> {
  const d = t.dialogs;
  const list: DiagItem[] = await commands
    .diagnose()
    .catch((err: unknown) => [{ level: 'error' as const, name: d.diagnostics, detail: errorText(err), fix: '', action: '' }]);
  const bad = list.filter((x) => x.level === 'warn' || x.level === 'error').length;
  const rows = list
    .map((x) => {
      const label = x.level === 'ok' ? '' : fixLabel(x.action);
      const fix = x.fix && x.level !== 'ok' ? `<span class="dfix">${esc(x.fix)}</span>` : '';
      const act = label ? `<button type="button" class="btn small dact" data-diag-action="${esc(x.action)}">${label}</button>` : '';
      return `<div class="drow ${x.level}"><span class="dico">${DIAG_ICON[x.level]}</span><span><b>${esc(x.name)}</b> <span class="muted">${esc(x.detail)}</span>${fix}${act}</span></div>`;
    })
    .join('');
  const dlg = $<HTMLDialogElement>('#dlg');
  if (dlg.open) dlg.close();
  dialog(`<h3>${d.systemCheck}</h3><p>${bad ? d.attention(bad) : d.allGood}</p><div class="diag">${rows}</div>${closeOnly()}`);
  for (const btn of $$<HTMLButtonElement>('#dlgForm [data-diag-action]')) btn.addEventListener('click', () => void diagAction(btn));
}

/** A row's button: does what it says, then checks again. */
async function diagAction(btn: HTMLButtonElement): Promise<void> {
  const action = btn.dataset.diagAction ?? '';
  const inside = action.startsWith('extension-');
  for (const x of $$<HTMLButtonElement>('#dlgForm [data-diag-action]')) x.disabled = inside;
  if (inside) btn.textContent = t.dialogs.installing;
  // In another window it takes a while: the user checks again when it is done.
  if (!(await fix(action)) && !inside) return;
  // Closed meanwhile: the toast is enough.
  if ($<HTMLDialogElement>('#dlg').open) await showDiagnostics();
}

function planDialog(key: string): void {
  const [id = '', tool = 'claude'] = key.split('|');
  const cur = data.F?.plans[key];
  const acc = data.S?.accounts.find((a) => a.id === id);
  const d = t.dialogs;
  dialog(
    `<h3>${d.subscription(NAMES[tool as Tool])} · ${esc(acc?.name)}</h3>
        <p>${d.planHelp}</p>
        <label class="money">US$ <input type="number" name="usd" min="0" step="0.01" value="${cur ?? ''}" placeholder="${esc(d.planPlaceholder)}" autofocus></label>
        ${buttons(cancelBtn(' formnovalidate'), cur ? `<button class="btn" value="clear" formnovalidate>${t.common.remove}</button>` : '', okBtn(t.common.save))}`,
    async (fd, v) => {
      const usd = v === 'clear' ? null : parseFloat(field(fd, 'usd').replace(',', '.'));
      const r = await folderCall(commands.planSet(id, tool, usd && usd > 0 ? usd : null));
      if (r.state) data.F = r.state;
      if (!r.ok) toast(t.common.error(r.error));
      render();
    },
  );
}

/** Whether a backup location gets automatic copies when chosen (on, unless turned off before). */
const autoBackup = () => (data.B ? data.B.auto || !data.B.dir : true);

async function openFolder(b: HTMLButtonElement, path: string): Promise<void> {
  const entry = data.F?.entries.find((x) => x.path === path);
  const d = t.dialogs;
  const go = async () => {
    b.disabled = true;
    await folderDo(folderCall(commands.foldersOpen(path)), d.opening);
    setTimeout(() => (b.disabled = false), 3000);
  };
  const issues = await foldersCheck(path);
  if (!issues.length) return go();
  dialog(
    `<h3>${esc(d.beforeOpening(entry ? entry.name : path))}</h3>
        ${issues.map((x) => `<p>⚠ ${esc(x)}</p>`).join('')}
        <p>${d.connectFirstText}</p>
        ${buttons(cancelBtn(), `<button class="btn" value="ok">${d.openAnyway}</button>`, okBtn(d.connectFirst, 'login'))}`,
    async (_, v) => {
      if (v === 'ok') return go();
      const r = await folderCall(commands.profileOpen(entry ? entry.profile : ''));
      toast(r.ok ? d.openingWithAccount : t.common.error(r.error));
    },
  );
}

// ---------------- clicks ----------------
async function onClick(e: MouseEvent): Promise<void> {
  const b = (e.target as Element).closest('button');
  if (!b) return;
  const ds = b.dataset;
  const d = t.dialogs;

  if (ds.view) {
    if (b.classList.contains('side-btn')) b.blur();
    return showView(ds.view, ds.goSubtab);
  }

  if (b.classList.contains('subtab')) {
    const group = b.closest<HTMLElement>('[data-tabgroup]')?.dataset.tabgroup;
    if (group) {
      setSubtab(group, ds.subtab);
      if (group === 'settings') chatSettings.load();
      render();
    }
    return;
  }

  const seg = b.parentElement?.classList.contains('seg') ? b.parentElement : null;
  if (seg) {
    seg.querySelectorAll('button').forEach((x) => x.classList.toggle('on', x === b));
    if (seg.id === 'range') ui.range = Number(ds.v);
    if (seg.id === 'metric') ui.metric = ds.v === 'io' ? 'io' : 'all';
    if (seg.id === 'projGroup') {
      ui.projGroup = ds.v === 'category' ? 'category' : 'project';
      localStorage.setItem('projGroup', ui.projGroup);
    }
    if (seg.id === 'agHours') agents.setHours(Number(ds.v));
    if (seg.id === 'themeSeg') applyTheme(ds.v);
    if (seg.id === 'langSeg') return setLanguage(ds.v);
    return render();
  }

  if (b.id === 'refresh') {
    b.disabled = true;
    b.textContent = t.top.refreshing;
    data.S = await commands.refresh();
    b.disabled = false;
    b.textContent = t.top.refresh;
    void reloadFolders();
    return render();
  }

  if (ds.fix) {
    b.disabled = true;
    if (ds.fix.startsWith('extension-')) b.textContent = d.installing;
    await fix(ds.fix);
    b.disabled = false;
    return loadPrograms();
  }
  if (ds.programsCheck !== undefined) {
    b.disabled = true;
    b.textContent = d.checking;
    return loadPrograms();
  }
  if (ds.updateSee) return void commands.linkOpen(ds.updateSee).catch((err: unknown) => toast(t.common.error(errorText(err))));
  if (ds.updateLater) {
    localStorage.setItem('updateLater', ds.updateLater);
    return renderUpdate();
  }
  if (b.id === 'updateLook') {
    b.disabled = true;
    b.textContent = t.update.looking;
    try {
      data.S = await commands.updateLook();
      // Asked for: it is shown even if it was put off.
      localStorage.removeItem('updateLater');
      toast(data.S.update ? t.update.available(data.S.update.version) : t.update.latest);
    } catch (err) {
      toast(t.common.error(errorText(err)));
    }
    b.disabled = false;
    b.textContent = t.update.look;
    return render();
  }
  if (ds.startHide !== undefined) {
    localStorage.setItem('startHidden', '1');
    return render();
  }
  if (ds.catFilter !== undefined) return folders.setCategoryFilter(ds.catFilter);
  if (ds.catAdd !== undefined) return folders.addCategoryDialog();
  if (ds.catAssign !== undefined) return folders.assignCategoryDialog(ds.catAssign);
  if (ds.catDel !== undefined) return folders.deleteCategoryDialog(ds.catDel);
  if (ds.fFav) return folders.toggleFavorite(ds.fFav);
  if (ds.expand) {
    ui.expanded[ds.expand] = true;
    return render();
  }
  if (ds.projAll !== undefined) {
    ui.allProjects = true;
    return render();
  }
  if (ds.sessAll !== undefined) {
    ui.allSessions = true;
    return render();
  }

  // Suggestions
  if (ds.sgHide) return folders.hideSuggestion(ds.sgHide);
  if (ds.sgAdd) {
    const path = ds.sgAdd;
    return dialog(
      `<h3>${esc(d.addNamed(baseName(path)))}</h3>
        <p class="muted">${esc(path)}</p>
        <p>${d.chooseAccountProject}</p>
        <div class="dlg-picks">${folders.accountPicker('', { name: 'profile' })}</div>
        ${buttons(cancelBtn(), okBtn(t.common.addProject))}`,
      async (fd) => {
        await folderDo(folderCall(commands.foldersAdd([path], field(fd, 'profile'))), t.common.projectAdded);
        void loadFolderExtras();
      },
    );
  }

  // System
  if (b.id === 'logView') {
    const text = await commands.logGet().catch(errorText);
    return dialog(`<h3>${d.log}</h3><pre class="logbox">${esc(text || d.logEmpty)}</pre>${closeOnly()}`);
  }
  if (b.id === 'dataDir') return void commands.dataDirOpen();
  if (b.id === 'diag') return runDiagnostics(b);

  if (ds.plan) return planDialog(ds.plan);

  // Backup
  if (ds.bkPlace !== undefined) return settings.backupSet(ds.bkPlace, autoBackup());
  if (b.id === 'bkOther') {
    const dir = await commands.backupPickDir();
    if (dir) await settings.backupSet(dir, autoBackup());
    return;
  }
  if (b.id === 'bkOff') return settings.backupSet(null, false);
  if (b.id === 'bkNow') {
    try {
      data.B = await commands.backupNow();
      toast(t.backup.saved);
    } catch (err) {
      toast(t.common.error(errorText(err)));
    }
    return settings.renderBackup();
  }
  if (ds.bkRestore !== undefined) {
    const file = ds.bkRestore || null;
    return dialog(
      `<h3>${d.restoreTitle}</h3><p>${d.restoreText}</p><p>${d.restoreSignIns}</p>${buttons(cancelBtn(), okBtn(t.backup.restore))}`,
      async () => {
        try {
          if (await commands.backupRestore(file)) {
            toast(d.restored);
            void reloadFolders();
          }
        } catch (err) {
          toast(t.common.error(errorText(err)));
        }
      },
    );
  }

  // VS Code windows opened without their account
  if (ds.fReopen !== undefined) {
    b.disabled = true;
    b.textContent = d.reopenChecking;
    try {
      const done = await commands.foldersReopen();
      toast(done.length ? d.synced(done.join(', ')) : d.allSynced);
    } catch (err) {
      toast(t.common.error(errorText(err)));
    }
    b.disabled = false;
    b.textContent = t.common.syncWindows;
    return;
  }

  // Accounts
  if (ds.aLogin !== undefined) {
    b.disabled = true;
    const r = await folderCall(commands.profileOpen(ds.aLogin));
    toast(r.ok ? d.openingSignIn : t.common.error(r.error));
    setTimeout(() => (b.disabled = false), 3000);
    return;
  }
  if (ds.aKeyFile !== undefined) {
    return void commands.accountKeyFile(ds.aKeyFile).catch((err: unknown) => toast(t.common.error(errorText(err))));
  }
  if (ds.aKey !== undefined) {
    const id = ds.aKey;
    const w = t.accounts;
    return dialog(
      `<h3>${esc(w.keyTitle(data.S?.accounts.find((a) => a.id === id)?.name ?? ''))}</h3>
        ${w.keySteps}
        <p class="muted">${w.keyPrivacy}</p>
        ${buttons(cancelBtn(), okBtn(w.openKeyFile))}`,
      () => commands.accountKeyFile(id).catch((err: unknown) => toast(t.common.error(errorText(err)))),
    );
  }
  if (ds.aRename !== undefined) {
    const id = ds.aRename;
    const acc = data.S?.accounts.find((a) => a.id === id);
    return dialog(
      `<h3>${d.renameTitle}</h3>
        <label class="fl">${d.accountName}</label>
        <input type="text" name="name" maxlength="40" value="${esc(acc?.name)}" placeholder="${esc(d.renamePlaceholder)}" autofocus>
        ${buttons(cancelBtn(), okBtn(t.common.save))}`,
      (fd) => accountDo(folderCall(commands.profileRename(id, field(fd, 'name'))), d.renamed),
    );
  }
  if (ds.aRemove !== undefined) {
    const id = ds.aRemove;
    const acc = data.S?.accounts.find((a) => a.id === id);
    const n = data.F?.entries.filter((x) => x.profile === id).length ?? 0;
    const moved = n ? esc(d.moved(n, data.S?.accounts[0]?.name ?? '')) : '';
    return dialog(
      `<h3>${esc(d.removeTitle(acc?.name ?? ''))}</h3>
        <p>${moved}${d.keepsFolder}</p>
        ${buttons(cancelBtn(), okBtn(d.remove))}`,
      () => accountDo(folderCall(commands.profileRemove(id)), d.removed),
    );
  }
  if (ds.aAdd !== undefined) {
    const own = accounts.signInOptions(data.S?.accounts[0]?.name ?? '');
    return dialog(
      `<h3>${d.newTitle}</h3>
        <label class="fl">${d.accountName}</label>
        <input type="text" name="name" maxlength="40" placeholder="${esc(d.newPlaceholder)}" required autofocus>
        <label class="fl">${d.perTool}</label>
        <div class="dlg-picks">${pickerHtml({ name: 'claude', value: 'own', tag: 'Claude', options: own })}${pickerHtml({ name: 'codex', value: 'normal', tag: 'Codex', options: own })}</div>
        <p>${d.afterCreate}</p>
        ${buttons(cancelBtn(' formnovalidate'), okBtn(d.create))}`,
      (fd) =>
        accountDo(
          folderCall(commands.profileAdd(field(fd, 'name'), field(fd, 'claude') === 'own', field(fd, 'codex') === 'own')),
          d.created,
        ),
    );
  }

  // Projects
  if (ds.fOpen) return openFolder(b, ds.fOpen);
  if (ds.fTerm) {
    return void commands.foldersTerminal(ds.fTerm).catch((err: unknown) => toast(t.common.error(errorText(err))));
  }
  if (ds.fFold !== undefined) return folders.toggleFold(ds.fFold);
  if (ds.fDel) return void folderDo(folderCall(commands.foldersRemove(ds.fDel)), d.projectRemoved);
  if (ds.fAdd) {
    const picked = await commands.foldersPickDir().catch(() => null);
    if (!picked) return;
    const sa = t.smartAdd;
    const cats = loadCats();
    let wsList = [...picked.workspaces];
    let chosenWs = wsList[0] ?? '';
    const hasDetected = wsList.length > 0;

    const catPickHtml = pickerHtml({
      name: 'category',
      value: '',
      options: [{ v: '', label: t.categories.assignNone }, ...cats.map((c) => ({ v: c, label: c }))],
    });

    const wsPickerHtml = () => {
      const pick = wsList.length
        ? pickerHtml({
            name: 'wsPath',
            value: chosenWs,
            options: wsList.map((w) => ({ v: w, label: baseName(w), hint: w })),
          })
        : `<input type="hidden" name="wsPath" value="">`;
      const btnLbl = wsList.length ? sa.changeFile : sa.chooseFile;
      return `<div class="mode-ws" id="smartWsBox">${pick}<button type="button" class="btn small" id="pickWsFile">${btnLbl}</button></div>`;
    };

    dialog(
      `<h3>${sa.title}</h3>
        <p><b>${esc(picked.name)}</b> <span class="muted">${esc(picked.path)}</span></p>
        <label class="fl">${sa.accountLabel}</label>
        <div class="dlg-picks">${folders.accountPicker('', { name: 'profile' })}</div>
        <label class="fl">${sa.categoryLabel}</label>
        <div class="dlg-cat-row">${catPickHtml}<input type="text" name="newCategory" maxlength="32" placeholder="${esc(t.categories.newPlaceholder)}" aria-label="${esc(t.categories.newLabel)}"></div>
        <label class="fl">${sa.modeLabel}</label>
        <div class="mode-cards">
          <label class="mode-card">
            <input type="radio" name="mode" value="folder"${hasDetected ? '' : ' checked'}>
            <div class="mode-body">
              <div class="mode-head"><span>📁</span><b>${sa.folderTitle}</b></div>
              <span class="mode-desc">${sa.folderDesc}</span>
            </div>
          </label>
          <label class="mode-card">
            <input type="radio" name="mode" value="workspace"${hasDetected ? ' checked' : ''}>
            <div class="mode-body">
              <div class="mode-head"><span>🗂</span><b>${sa.workspaceTitle}</b>${hasDetected ? `<span class="pill ok">${sa.detected}</span>` : ''}</div>
              <span class="mode-desc">${sa.workspaceDesc}</span>
              ${wsPickerHtml()}
            </div>
          </label>
        </div>
        ${buttons(cancelBtn(), okBtn(sa.addBtn))}`,
      (fd) => {
        const mode = field(fd, 'mode');
        const profile = field(fd, 'profile');
        const chosenCat = field(fd, 'newCategory').trim() || field(fd, 'category').trim();
        const targetPath = mode === 'workspace' ? field(fd, 'wsPath') || chosenWs : picked.path;
        if (mode === 'workspace' && !targetPath) {
          toast(sa.noFilePicked);
          return;
        }
        if (chosenCat) setProjectCategory(targetPath, chosenCat, locale());
        void folderDo(folderCall(commands.foldersAdd([targetPath], profile)), (n) => (n ? d.projectsAdded(n) : d.nothingSelected));
      },
    );

    const bindWsBtn = () => {
      document.querySelector('#pickWsFile')?.addEventListener('click', (ev) => {
        ev.preventDefault();
        void commands.foldersPickWorkspaceFile().then((file) => {
          if (!file) return;
          if (!wsList.includes(file)) wsList = [file, ...wsList];
          chosenWs = file;
          const wsRadio = document.querySelector<HTMLInputElement>('dialog input[name="mode"][value="workspace"]');
          if (wsRadio) wsRadio.checked = true;
          const box = document.querySelector('#smartWsBox');
          if (box) {
            box.outerHTML = wsPickerHtml();
            bindWsBtn();
          }
        });
      });
    };
    bindWsBtn();
    return;
  }
}

document.addEventListener('click', (e) => void onClick(e));

// Search filter in Projects
document.addEventListener('input', (e) => {
  const el = e.target as HTMLInputElement;
  if (el.id === 'folderSearch') {
    ui.folderQuery = el.value;
    folders.render();
  }
});

// Picker changes: a project's account, from its row in Projects
document.addEventListener('pick', (e) => {
  const path = (e.target as HTMLElement).dataset.fAcct;
  if (path === undefined) return;
  const entry = data.F?.entries.find((x) => x.path === path);
  const v = (e as PickEvent).detail.value;
  if (!entry || v === entry.profile) return;
  const name = data.F?.profiles.find((x) => x.id === v)?.name ?? '';
  void folderDo(folderCall(commands.foldersSet(entry.path, v)), t.dialogs.switched(entry.name, name));
});

// Picker changes: an account's sign-in place for a tool
document.addEventListener('pick', (e) => {
  const p = e.target as HTMLElement;
  const id = p.dataset.aTools;
  const tool = p.dataset.aTool;
  if (id === undefined || (tool !== 'claude' && tool !== 'codex')) return;
  const acc = data.S?.accounts.find((a) => a.id === id);
  if (!acc) return;
  const want = { claude: acc.claude.own, codex: acc.codex.own, [tool]: (e as PickEvent).detail.value === 'own' };
  void accountDo(folderCall(commands.profileTools(acc.id, want.claude, want.codex)));
});

// Switches
const SWITCHES: Record<string, (on: boolean) => Promise<AppState>> = {
  autostart: commands.setAutostart,
  explorer: (on) => commands.setExplorer(on).catch(() => commands.stateGet()),
  startmenu: (on) => commands.setStartMenu(on).catch(() => commands.stateGet()),
  widget: commands.setWidget,
  notify: commands.setNotify,
  weekly: commands.setWeekly,
  nagents: commands.setNotifyAgents,
  nprojects: commands.setNotifyProjects,
  updates: commands.setUpdates,
};
document.addEventListener('change', (e) => {
  const el = e.target as HTMLInputElement;
  const set = SWITCHES[el.id];
  if (set) {
    void set(el.checked).then((s) => {
      data.S = s;
      render();
    });
  } else if (el.id === 'tech') {
    ui.tech = el.checked;
    localStorage.setItem('tech', ui.tech ? '1' : '0');
    document.body.classList.toggle('tech', ui.tech);
    if (!ui.tech && ui.subtabs.usage === 'models') setSubtab('usage', 'overview');
    render();
  } else if (el.id === 'bkAuto') {
    void settings.backupSet(data.B?.dir, el.checked);
  }
});

// Help (?) tooltips
function helpShow(h: HTMLElement): void {
  const tip = $('#tip');
  const r = h.getBoundingClientRect();
  tip.innerHTML = `<div class="hl">${esc(h.dataset.help)}</div>`;
  tip.hidden = false;
  tip.style.left = `${Math.max(8, Math.min(innerWidth - tip.offsetWidth - 8, r.left - 10))}px`;
  tip.style.top = `${r.bottom + tip.offsetHeight + 12 > innerHeight ? r.top - tip.offsetHeight - 6 : r.bottom + 6}px`;
}
const helpHide = () => ($('#tip').hidden = true);
const helpOf = (e: Event) => (e.target instanceof Element ? e.target.closest<HTMLElement>('.help') : null);
document.addEventListener('mouseover', (e) => {
  const h = helpOf(e);
  if (h) helpShow(h);
});
document.addEventListener('mouseout', (e) => {
  if (helpOf(e)) helpHide();
});
document.addEventListener('focusin', (e) => {
  const h = helpOf(e);
  if (h && h === e.target) helpShow(h);
});
document.addEventListener('focusout', (e) => {
  if (helpOf(e) === e.target) helpHide();
});

// Window
let resizeTimer: ReturnType<typeof setTimeout> | undefined;
window.addEventListener('resize', () => {
  clearTimeout(resizeTimer);
  resizeTimer = setTimeout(render, 120);
});
window.addEventListener('focus', () => {
  // Back from installing something the start guide asked for.
  if (ui.view === 'summary' && data.P?.some((x) => x.level === 'error')) void loadPrograms();
  if (ui.view === 'folders') {
    void reloadFolders();
    void loadFolderExtras();
  }
});
window.matchMedia('(prefers-color-scheme: light)').addEventListener('change', render);
setInterval(render, 60e3);
document.addEventListener('contextmenu', (e) => {
  if (!(e.target as Element).closest('input, textarea, [contenteditable="true"]')) e.preventDefault();
});

// Custom integrated titlebar controls
const win = getCurrentWindow();
const titlebar = document.querySelector('#titlebar');
titlebar?.addEventListener('mousedown', (e) => {
  const me = e as MouseEvent;
  if (me.button !== 0 || (me.target instanceof Element && me.target.closest('button'))) return;
  void win.startDragging();
});
titlebar?.addEventListener('dblclick', (e) => {
  if (e.target instanceof Element && e.target.closest('button')) return;
  void win.toggleMaximize();
});
document.querySelector('#winMin')?.addEventListener('click', () => void win.minimize());
document.querySelector('#winMax')?.addEventListener('click', () => void win.toggleMaximize());
document.querySelector('#winClose')?.addEventListener('click', () => void win.close());

// Language: the backend keeps the choice; a change repaints the static texts and
// everything rendered from scripts.
async function setLanguage(next: string | undefined): Promise<void> {
  if (setLang(next)) showView(ui.view);
  data.S = await commands.setLanguage(lang());
  render();
}

function onState(s: AppState): void {
  data.S = s;
  setTable(s.prices);
  if (setLang(s.lang)) return showView(ui.view);
  render();
}

// Start
applyTheme(ui.theme);
document.body.classList.toggle('tech', ui.tech);
applyTexts();
initPickers();
void listenState(onState);
// A place is "view" or "view|group:tab" (the widget's "Customize" goes to settings|settings:general).
void events.goto.listen((e) => {
  const [v, sub] = e.payload.split('|');
  showView(v, sub);
});
const [fromHash, hashSub] = decodeURIComponent(location.hash.slice(1)).split('|');
if (isView(fromHash)) ui.view = fromHash;
void commands.stateGet().then((s) => {
  onState(s);
  showView(ui.view, hashSub);
  void loadPrograms();
});
