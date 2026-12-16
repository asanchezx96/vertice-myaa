// Panel: Projects (flat list with user-managed category filters, plus detected folders).
import type { EntryView } from '../../lib/api';
import {
  CATS_KEY,
  PROJ_CATS_KEY,
  categoryIn,
  isFav,
  loadCats,
  loadFavs,
  loadProjCats,
  pathKey,
  toggleFavInStorage,
} from '../../lib/categories';
import { esc, fmt, lastDays, num } from '../../lib/format';
import { locale, t } from '../../lib/i18n';
import { pickerHtml, type PickOption, type PickerSpec } from '../../lib/picker';
import { fmtUsd, price } from '../../lib/pricing';
import { $, data, dialog, field, ownerOf, projectRows, toast, ui, usdHtml } from '../state';

const loadSet = (key: string): Set<string> => {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(key) ?? '[]');
    return new Set(Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []);
  } catch {
    return new Set();
  }
};

const folded = loadSet('ffold');
const hiddenSuggestions = loadSet('sgHide');
let categories: string[] = loadCats();
let projCats: Record<string, string> = loadProjCats();
let favs: Set<string> = loadFavs();
let activeCat = localStorage.getItem('vertice:activeCat') ?? '__all__';

const categoryOf = (p: string): string => categoryIn(categories, projCats, p);

function saveCats(): void {
  localStorage.setItem(CATS_KEY, JSON.stringify(categories));
  localStorage.setItem(PROJ_CATS_KEY, JSON.stringify(projCats));
}

export function reloadCategories(): void {
  categories = loadCats();
  projCats = loadProjCats();
  favs = loadFavs();
}

export function toggleFavorite(path: string): void {
  favs = toggleFavInStorage(path);
  render();
}

export function setCategoryFilter(cat: string): void {
  activeCat = cat;
  localStorage.setItem('vertice:activeCat', activeCat);
  render();
}

export function addCategoryDialog(assignToPath?: string): void {
  const c = t.categories;
  dialog(
    `<h3>${c.newTitle}</h3>
      <label class="fl">${c.newLabel}</label>
      <input type="text" name="cat" maxlength="32" placeholder="${esc(c.newPlaceholder)}" required autofocus>
      <div class="btns"><button class="btn" value="cancel" formnovalidate>${t.common.cancel}</button><button class="btn primary" value="ok">${t.common.save}</button></div>`,
    (fd) => {
      const name = field(fd, 'cat').trim();
      if (!name) return;
      if (!categories.some((x) => x.toLowerCase() === name.toLowerCase())) {
        categories = [...categories, name].sort((a, b) => a.localeCompare(b, locale(), { sensitivity: 'base' }));
      }
      const canonical = categories.find((x) => x.toLowerCase() === name.toLowerCase()) ?? name;
      if (assignToPath) projCats[pathKey(assignToPath)] = canonical;
      saveCats();
      toast(c.created);
      render();
    },
  );
}

export function assignCategoryDialog(path: string): void {
  const e = data.F?.entries.find((x) => x.path === path);
  if (!e) return;
  const c = t.categories;
  const cur = categoryOf(path);
  const opts: PickOption[] = [{ v: '', label: c.assignNone }, ...categories.map((cat) => ({ v: cat, label: cat }))];
  dialog(
    `<h3>${esc(c.assignTitle(e.name))}</h3>
      <div class="dlg-picks">${pickerHtml({ name: 'cat', value: cur, options: opts })}</div>
      <div class="btns">
        <button class="btn" value="new" style="margin-right:auto">${c.newCategory}</button>
        <button class="btn" value="cancel">${t.common.cancel}</button>
        <button class="btn primary" value="ok">${t.common.save}</button>
      </div>`,
    (fd, v) => {
      if (v === 'new') {
        addCategoryDialog(path);
        return;
      }
      const chosen = field(fd, 'cat');
      if (chosen) projCats[pathKey(path)] = chosen;
      else Reflect.deleteProperty(projCats, pathKey(path));
      saveCats();
      render();
    },
  );
}

export function deleteCategoryDialog(name: string): void {
  const c = t.categories;
  dialog(
    `<h3>${esc(name)}</h3>
      <p>${esc(c.deleteConfirm(name))}</p>
      <div class="btns"><button class="btn" value="cancel">${t.common.cancel}</button><button class="btn primary" value="ok">${t.common.remove}</button></div>`,
    () => {
      categories = categories.filter((x) => x !== name);
      for (const [k, v] of Object.entries(projCats)) {
        if (v === name) Reflect.deleteProperty(projCats, k);
      }
      if (activeCat === name) activeCat = '__all__';
      saveCats();
      toast(c.removed);
      render();
    },
  );
}

/** Account picker for a project (the dialogs use it). */
export function accountPicker(selected: string, extra: Partial<PickerSpec> = {}): string {
  const opts: PickOption[] = (data.F?.profiles ?? []).map((p) => ({
    v: p.id,
    label: p.name,
    hint: p.id ? t.folders.own([p.claude && 'Claude', p.codex && 'Codex'].filter((x): x is string => !!x)) : t.folders.mainAccount,
    color: p.color ?? 'var(--axis)',
  }));
  if (selected && !opts.some((o) => o.v === selected)) {
    opts.push({ v: selected, label: t.common.removedAccount, disabled: true, color: 'var(--critical)' });
  }
  return pickerHtml({ value: selected, tag: t.common.account, options: opts, ...extra });
}

function accountButton(e: EntryView): string {
  const p = data.F?.profiles.find((x) => x.id === e.profile);
  const name = p ? p.name : t.common.removedAccount;
  const color = p ? (p.color ?? 'var(--axis)') : 'var(--critical)';
  return `<button type="button" class="pick-btn facct" data-f-change="${esc(e.path)}" title="${esc(t.folders.accountTitle)}">
      <span class="pick-tag">${t.common.account}</span><span class="dot" style="background:${color}"></span><span class="pick-cur">${esc(name)}</span><span class="facct-lock">${t.folders.change}</span>
    </button>`;
}

/** Size of the context files loaded with every message, and what that costs in cache reads. */
function memoryHtml(e: EntryView): string {
  const m = data.MEM[e.path];
  const usage = data.S?.usage;
  if (!m || !usage) return '';
  const tk = {
    claude: m.claude.reduce((n, f) => n + f.tokens, 0),
    codex: m.codex.reduce((n, f) => n + f.tokens, 0),
  };
  if (!tk.claude && !tk.codex) return '';
  let usd = 0;
  let calls = 0;
  const days = lastDays(30);
  for (const [path, tools] of Object.entries(usage.projects)) {
    if (ownerOf(path) !== e) continue;
    for (const tool of ['claude', 'codex'] as const) {
      const agg = tools[tool];
      if (!tk[tool] || !agg) continue;
      for (const d of days) {
        for (const [model, r] of Object.entries(agg[d] ?? {})) {
          const p = price(model);
          calls += r.n;
          if (p) usd += (r.n * tk[tool] * p.cr) / 1e6;
        }
      }
    }
  }
  const list = [
    ...m.claude.map((f) => `Claude · ${f.file} · ${fmt(f.tokens)}`),
    ...m.codex.map((f) => `Codex · ${f.file} · ${fmt(f.tokens)}`),
  ].join('\n');
  const big = tk.claude > 10000 || tk.codex > 10000;
  const tip = t.folders.memoryTip(list, num(calls), fmtUsd(usd), big);
  const size = `${fmt(tk.claude || tk.codex)}${tk.claude && tk.codex ? ` + ${fmt(tk.codex)}` : ''}`;
  return `<span class="fmem${big ? ' big' : ''}" title="${esc(tip)}">📄 ${size} tok${usd >= 0.01 ? ` · ≈ ${fmtUsd(usd)}${t.common.perMonth}` : ''}</span>`;
}

type FolderUse = Map<string, { tok: number; usd: number; unpriced: number }>;

function folderUsage(): FolderUse {
  const out: FolderUse = new Map();
  for (const r of projectRows(lastDays(30))) {
    const e = ownerOf(r.path);
    if (!e) continue;
    const u = out.get(e.path) ?? { tok: 0, usd: 0, unpriced: 0 };
    u.tok += r.tok;
    u.usd += r.usd;
    u.unpriced += r.unpriced;
    out.set(e.path, u);
  }
  return out;
}

function gitHtml(e: EntryView): string {
  const g = data.GIT[e.path];
  if (!g || !ui.tech) return '';
  const f = t.folders;
  const title = [
    f.branch(g.branch),
    g.changes ? f.changedFiles(g.changes) : f.noChanges,
    g.ahead ? f.toPush(g.ahead) : '',
    g.behind ? f.toPull(g.behind) : '',
  ]
    .filter(Boolean)
    .join(' · ');
  return `<span class="fgit${g.changes || g.ahead ? ' dirty' : ''}" title="${esc(title)}">⎇ ${esc(g.branch)}${g.changes ? ` · ${g.changes}` : ''}${g.ahead ? ` ↑${g.ahead}` : ''}${g.behind ? ` ↓${g.behind}` : ''}</span>`;
}

function projectRow(e: EntryView, use: FolderUse | null): string {
  const u = use?.get(e.path);
  const usage = u ? `<span class="fuse" title="${esc(t.folders.activityTitle)}">${fmt(u.tok)} tok · ${usdHtml(u)}</span>` : '';
  const warn: string[] = [];
  if (!e.exists) warn.push(t.folders.notFound);
  if (e.missing) warn.push(t.folders.accountRemoved);
  const cat = categoryOf(e.path);
  const fav = isFav(favs, e.path);
  const favBtn = `<button type="button" class="fav-btn${fav ? ' on' : ''}" data-f-fav="${esc(e.path)}" title="${esc(fav ? t.categories.unpinTitle : t.categories.pinTitle)}" aria-pressed="${fav}">${fav ? '★' : '☆'}</button>`;
  const catBtn = `<button type="button" class="cat-chip${cat ? ' set' : ''}" data-cat-assign="${esc(e.path)}" title="${esc(t.categories.assignTitle(e.name))}">${cat ? esc(cat) : t.categories.assign}</button>`;

  return `<div class="prow">
      <div class="pmain">
        <div class="ptop">
          ${favBtn}
          <span>${e.kind === 'workspace' ? '🗂' : '📁'}</span>
          <b>${esc(e.name)}</b>
          ${catBtn}
          ${warn.length ? `<span class="warn">${warn.join(' · ')}</span>` : ''}
          ${gitHtml(e)}${usage}${ui.tech ? memoryHtml(e) : ''}
        </div>
        <div class="psub" title="${esc(e.path)}">${esc(e.path)}</div>
      </div>
      <div class="facts">
        ${accountButton(e)}
        <button class="fterm" data-f-term="${esc(e.path)}" title="${esc(t.common.terminalTitle)}" aria-label="${esc(t.common.terminal)}"${e.exists && !e.missing ? '' : ' disabled'}>&gt;_</button>
        <button class="fopen" data-f-open="${esc(e.path)}"${e.exists && !e.missing ? '' : ' disabled'}>
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M6 3h7v7M13 3 4 12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>${t.folders.open}
        </button>
      </div>
      <button class="icon-btn danger" title="${esc(t.folders.removeTitle)}" data-f-del="${esc(e.path)}">✕</button>
    </div>`;
}

// Keep folderTree exported for unit tests.
interface TreeNode {
  name: string;
  path: string;
  entry?: EntryView;
  kids: Map<string, TreeNode>;
}

export interface FolderNode {
  name: string;
  path: string;
  entry: EntryView | undefined;
  kids: FolderNode[];
  count: number;
}

export function folderTree(entries: EntryView[], loc: string = locale()): FolderNode[] {
  const root: TreeNode = { name: '', path: '', kids: new Map() };
  for (const e of entries) {
    let n = root;
    let acc = '';
    for (const seg of e.path.split(/[\\/]/).filter(Boolean)) {
      acc = acc ? `${acc}\\${seg}` : seg;
      const k = seg.toLowerCase();
      let next = n.kids.get(k);
      if (!next) n.kids.set(k, (next = { name: seg, path: acc, kids: new Map() }));
      n = next;
    }
    n.entry = e;
  }
  const shape = (n: TreeNode): FolderNode => {
    let cur = n;
    let name = n.name;
    while (!cur.entry && cur.kids.size === 1) {
      const only = [...cur.kids.values()][0];
      if (!only || (only.entry && !only.kids.size)) break;
      cur = only;
      name += `\\${cur.name}`;
    }
    const kids = [...cur.kids.values()]
      .map(shape)
      .sort((a, b) => Number(!!a.entry) - Number(!!b.entry) || a.name.localeCompare(b.name, loc, { sensitivity: 'base' }));
    return { name, path: cur.path, entry: cur.entry, kids, count: (cur.entry ? 1 : 0) + kids.reduce((s, k) => s + k.count, 0) };
  };
  return [...root.kids.values()].map(shape);
}

function categoryBar(entries: EntryView[]): string {
  const c = t.categories;
  const counts = new Map<string, number>();
  let noneCount = 0;
  let favCount = 0;
  for (const e of entries) {
    if (isFav(favs, e.path)) favCount++;
    const cat = categoryOf(e.path);
    if (cat) counts.set(cat, (counts.get(cat) ?? 0) + 1);
    else noneCount++;
  }
  if (activeCat !== '__all__' && activeCat !== '__none__' && activeCat !== '__fav__' && !categories.includes(activeCat)) {
    activeCat = '__all__';
  }
  if (activeCat === '__fav__' && !favCount) activeCat = '__all__';
  const pills = [
    `<button type="button" class="cat-pill${activeCat === '__all__' ? ' on' : ''}" data-cat-filter="__all__">${c.all} <span class="cc">${entries.length}</span></button>`,
    ...(favCount
      ? [
          `<button type="button" class="cat-pill${activeCat === '__fav__' ? ' on' : ''}" data-cat-filter="__fav__">★ ${c.favorites} <span class="cc">${favCount}</span></button>`,
        ]
      : []),
    ...categories.map(
      (cat) => `<span class="cat-wrap">
        <button type="button" class="cat-pill${activeCat === cat ? ' on' : ''}" data-cat-filter="${esc(cat)}">${esc(cat)} <span class="cc">${counts.get(cat) ?? 0}</span></button>
        <button type="button" class="cat-del" data-cat-del="${esc(cat)}" title="${esc(t.common.remove)}">×</button>
      </span>`,
    ),
    ...(categories.length && noneCount
      ? [
          `<button type="button" class="cat-pill${activeCat === '__none__' ? ' on' : ''}" data-cat-filter="__none__">${c.uncategorized} <span class="cc">${noneCount}</span></button>`,
        ]
      : []),
    `<button type="button" class="cat-pill add" data-cat-add>${c.newCategory}</button>`,
  ];
  return `<div class="cat-bar">${pills.join('')}</div>`;
}

export function render(): void {
  const F = data.F;
  if (!F) return;
  reloadCategories();
  const f = t.folders;
  const use = data.S ? folderUsage() : null;
  const q = ui.folderQuery.trim().toLowerCase();

  let list = [...F.entries].sort(
    (a, b) => Number(isFav(favs, b.path)) - Number(isFav(favs, a.path)) || a.name.localeCompare(b.name, locale(), { sensitivity: 'base' }),
  );
  if (activeCat === '__fav__') list = list.filter((e) => isFav(favs, e.path));
  else if (activeCat === '__none__') list = list.filter((e) => !categoryOf(e.path));
  else if (activeCat !== '__all__') list = list.filter((e) => categoryOf(e.path) === activeCat);
  if (q) {
    list = list.filter(
      (e) => e.name.toLowerCase().includes(q) || e.path.toLowerCase().includes(q) || categoryOf(e.path).toLowerCase().includes(q),
    );
  }

  const sugg = data.SG.filter((x) => !hiddenSuggestions.has(x.path));
  const counts: [string, string][] = [
    ['#tabMineCount', String(F.entries.length)],
    ['#tabSuggCount', String(sugg.length)],
    ['#badgeFolders', sugg.length ? String(sugg.length) : ''],
  ];
  for (const [sel, txt] of counts) {
    const el = document.querySelector(sel);
    if (el) el.textContent = txt;
  }

  const active = document.activeElement;
  const typing = active instanceof HTMLInputElement && active.id === 'folderSearch';
  const caret = typing ? active.selectionStart : null;

  const has = F.entries.length > 0;
  const toolbar = `<div class="f-toolbar">
        <button class="btn small primary" data-f-add="smart">+ ${t.common.addProject}</button>
        ${has ? `<input id="folderSearch" class="f-search" type="search" placeholder="${esc(f.filter)}" value="${esc(ui.folderQuery)}" aria-label="${esc(f.filterLabel)}">` : ''}
        ${has ? `<button class="btn small" style="margin-left:auto" data-f-reopen title="${esc(f.syncTitle)}">${t.common.syncWindows}</button>` : ''}
      </div>`;
  const cats = has ? categoryBar(F.entries) : '';
  const body = !has
    ? `<div class="empty-state scroll-y">
            <div class="empty-ico">📁</div>
            <b>${f.empty}</b>
            <span class="muted">${f.emptyText}</span>
            <button class="btn primary" style="margin-top:6px" data-f-add="smart">${f.addFirst}</button>
          </div>`
    : list.length
      ? `<div class="plist scroll-y">${list.map((e) => projectRow(e, use)).join('')}</div>`
      : `<div class="empty-state scroll-y"><div class="empty-ico">🔍</div><b>${f.noMatches}</b><span class="muted">${f.noMatchesText}</span></div>`;
  const tip = has ? `<div class="callout compact-callout" style="margin-top:10px"><span>💡</span><span>${f.openTip}</span></div>` : '';
  $('#fgroups').innerHTML = toolbar + cats + body + tip;

  if (typing) {
    const inp = document.querySelector<HTMLInputElement>('#folderSearch');
    if (inp) {
      inp.focus();
      if (caret != null) inp.setSelectionRange(caret, caret);
    }
  }

  $('#fsuggest').innerHTML = sugg.length
    ? `<div class="panel-head" style="flex:none">
          <div><h2>${f.detected}</h2><p class="panel-sub">${f.detectedSub}</p></div>
        </div>
        <div class="scroll-y">${sugg
          .map(
            (x) => `<div class="srow">
          <span class="fname" title="${esc(x.path)}"><span>📁</span><b>${esc(x.name)}</b> <span class="ppath">${esc(x.path)}</span></span>
          <span class="muted fuse">${fmt(x.tokens)} tokens</span>
          <button class="btn small primary" data-sg-add="${esc(x.path)}">${f.add}</button>
          <button class="icon-btn" title="${esc(f.hide)}" data-sg-hide="${esc(x.path)}">✕</button>
        </div>`,
          )
          .join('')}</div>`
    : `<div class="empty-state scroll-y">
          <div class="empty-ico">✓</div>
          <b>${f.caughtUp}</b>
          <span class="muted">${f.caughtUpText}</span>
        </div>`;
}

export function toggleFold(path: string): void {
  if (folded.has(path)) folded.delete(path);
  else folded.add(path);
  localStorage.setItem('ffold', JSON.stringify([...folded]));
  render();
}

export function hideSuggestion(path: string): void {
  hiddenSuggestions.add(path);
  localStorage.setItem('sgHide', JSON.stringify([...hiddenSuggestions]));
  render();
}
