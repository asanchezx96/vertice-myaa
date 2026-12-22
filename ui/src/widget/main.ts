// Floating widget: current limits and the 14-day trend of each tool, plus a projects button
// that unfolds the categories (as the panel sets them) and opens a project with its account, and
// another one that opens the chat (ui/src/chat).
import '../../widget.css';

import { commands, foldersCheck, onState, startDrag, type AppState, type EntryView, type LimitWindow, type View } from '../lib/api';
import { CATS_KEY, FAVS_KEY, PROJ_CATS_KEY, categoryIn, isFav, loadCats, loadFavs, loadProjCats } from '../lib/categories';
import { loadChatPrefs, saveChatPrefs } from '../lib/chatPrefs';
import { lastDays } from '../lib/format';
import { apply as applyTexts, locale, setLang, t } from '../lib/i18n';
import { dailyIo } from '../lib/usage';
import { loadWidgetPrefs, saveWidgetPrefs, WIDGET_PREFS_KEY, type Tool, type WidgetPrefs } from '../lib/widgetPrefs';

const DAYS = 14;

const fmts = new Map<string, Intl.NumberFormat>();
function fmt(n: number | undefined): string {
  const loc = locale();
  let f = fmts.get(loc);
  if (!f) fmts.set(loc, (f = new Intl.NumberFormat(loc, { notation: 'compact', maximumFractionDigits: 1 })));
  return f.format(Math.round(n ?? 0));
}
const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c] ?? c);

function spark(vals: number[], color: string): string {
  const W = 100;
  const H = 22;
  const max = Math.max(...vals, 1);
  const line = vals.map((v, i) => [(i / (vals.length - 1)) * W, H - 1 - (v / max) * (H - 3)].map((n) => n.toFixed(1)).join(',')).join(' ');
  return `<svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none">
    <polygon points="0,${H} ${line} ${W},${H}" fill="${color}" fill-opacity=".18"/>
    <polyline points="${line}" fill="none" stroke="${color}" stroke-width="1.5" vector-effect="non-scaling-stroke"/>
  </svg>`;
}

function until(ts: number): string {
  const m = Math.max(0, Math.round((ts - Date.now()) / 60000));
  if (m >= 1440) return `${Math.floor(m / 1440)} d ${Math.floor((m % 1440) / 60)} h`;
  if (m >= 60) return `${Math.floor(m / 60)} h ${m % 60} min`;
  return `${m} min`;
}

/** One limit: label, bar (or nothing in text mode) and percentage. */
function limit([label, w]: [string, LimitWindow], color: string, bars: boolean): string {
  const pct = Math.round(w.pct);
  const c = pct >= 90 ? 'var(--critical)' : color;
  const cls = pct >= 90 ? 'warn' : pct >= 70 ? 'mid' : '';
  const b = bars ? `<span class="bar"><i style="width:${Math.min(100, pct)}%;background:${c}"></i></span>` : '';
  return `<span class="li"><span class="lbl">${label}</span>${b}<span class="pct ${cls}">${pct}%</span></span>`;
}

const el = document.getElementById('w') as HTMLElement;
const toolsEl = document.getElementById('tools') as HTMLElement;
const chatBtn = document.getElementById('chat') as HTMLButtonElement;
const projBtn = document.getElementById('ptoggle') as HTMLButtonElement;
const projEl = document.getElementById('proj') as HTMLElement;

let P: WidgetPrefs = loadWidgetPrefs();

/** The window takes the size of the card (#w is as wide as its content). */
const fit = () => {
  const r = el.getBoundingClientRect();
  void commands.widgetSize(Math.ceil(r.right) + 6, Math.ceil(r.bottom) + 6);
};

function toolHtml(S: AppState, tool: Tool): string {
  const p = S.providers[tool];
  const color = `var(--${tool})`;
  const pinnedId = tool !== 'gemini' ? P.accounts[tool] : undefined;
  const act = (pinnedId !== undefined ? p.profiles.find((a) => a.id === pinnedId) : undefined) ?? p.profiles.find((a) => a.active);
  let ws = act?.live.windows ?? [];
  if (tool === 'gemini' && ws.length) ws = [ws.reduce((a, b) => (b.pct > a.pct ? b : a))];
  const first = ws[0];
  const gemLabel = first?.resetsAt && first.resetsAt - Date.now() <= 5.25 * 3600e3 ? '5 h' : t.widget.quota;
  const rows = (
    [
      [tool === 'gemini' ? gemLabel : '5 h', first],
      [t.widget.week, tool === 'gemini' || !P.week ? undefined : ws[1]],
    ] as [string, LimitWindow | undefined][]
  ).filter((r): r is [string, LimitWindow] => !!r[1]);
  const vals = dailyIo(S.usage?.[tool], lastDays(DAYS));

  // Check if the chosen account has a stale session (not renewed for >= staleDays).
  let staleBadge = '';
  if (act && tool !== 'gemini') {
    const acc = S.accounts.find((x) => x.id === act.id);
    const days = acc?.[tool].authAgeDays;
    if (days != null && days >= (S.staleDays || 30)) {
      staleBadge = `<span class="stale-dot" title="${esc(t.widget.staleWarn(days))}">⚠</span>`;
    }
  }
  const acctPart =
    act && p.profiles.length > 1
      ? tool !== 'gemini'
        ? `<button type="button" class="acct-btn" data-cycle="${tool}" title="${esc(t.widget.cycleAccount)}">${esc(act.label)} ▾</button>`
        : `<span class="acct">· ${esc(act.label)}</span>`
      : '';
  const name = `<span class="dot" style="background:${color}"></span><span class="name">${esc(p.name)}</span>${acctPart}${staleBadge}`;
  const reset = P.reset && first?.resetsAt ? `<span class="reset">↻ ${until(first.resetsAt)}</span>` : '';
  const today = P.today ? `<span class="today">${t.common.today} <b>${fmt(vals[vals.length - 1])}</b></span>` : '';
  const limits =
    P.limits === 'off'
      ? ''
      : `<div class="lim">${
          rows.length
            ? rows.map((r) => limit(r, color, P.limits === 'bars')).join('')
            : `<span class="empty">${act ? t.common.noReadingsYet : t.common.notConnected}</span>`
        }</div>`;
  const chart = P.chart ? `<div class="spark">${spark(vals, color)}</div>` : '';

  if (P.layout === 'rows') return `<section class="p"><div class="h">${name}</div>${limits}${chart}${today}${reset}</section>`;
  // Columns: today goes with the chart, or in the header when there is no chart.
  const head = `<div class="h">${name}${P.chart ? '' : today}${reset}</div>`;
  const foot = P.chart ? `<div class="foot">${chart}${today}</div>` : '';
  return `<section class="p">${head}${limits}${foot}</section>`;
}

function render(S: AppState): void {
  setLang(S.lang);
  P = loadWidgetPrefs();
  el.style.setProperty('--w-opacity', String(P.opacity));
  el.className = `${P.layout}${open ? ' open' : ''}`;
  const tools = P.order.filter((x) => !P.hidden.includes(x));
  toolsEl.innerHTML = tools.length
    ? tools.map((x) => toolHtml(S, x)).join('')
    : P.projects || P.chat
      ? ''
      : `<div class="empty hint">${t.widget.emptyHint}</div>`;
  toolsEl.hidden = !toolsEl.innerHTML;
  projBtn.hidden = !P.projects;
  chatBtn.hidden = !P.chat;
  chatBtn.title = t.widget.chat;
  chatBtn.setAttribute('aria-label', t.widget.chat);
  if (!P.projects) open = false;
  renderProjects();
}

// ---------------- projects ----------------
const NONE = '__none__';
let F: View | null = null;
let open = false;
/** Unfolded categories; kept between sessions. */
const unfolded = (() => {
  try {
    const v: unknown = JSON.parse(localStorage.getItem('vertice:wcats') ?? '[]');
    return new Set(Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []);
  } catch {
    return new Set<string>();
  }
})();
/** Project whose sign-in warning is showing: a second click opens it anyway. */
let warned: { path: string; issues: string[] } | null = null;
let busy = '';

function item(e: EntryView): string {
  const p = F?.profiles.find((x) => x.id === e.profile);
  const ok = e.exists && !e.missing;
  const color = p ? (p.color ?? '#777') : 'var(--critical)';
  const warn =
    warned?.path === e.path
      ? `<div class="pwarn">${warned.issues.map((x) => `⚠ ${esc(x)}`).join('<br>')}<br>${t.widget.openAgain}</div>`
      : '';
  return `<div class="prow"><button type="button" class="it${busy === e.path ? ' busy' : ''}" data-open="${esc(e.path)}" title="${esc(e.path)}"${ok ? '' : ' disabled'}>
      <span class="dot" style="background:${color}"></span><span class="nm">${e.kind === 'workspace' ? '🗂 ' : ''}${esc(e.name)}</span>
      <span class="pth">${esc(e.path)}</span><span class="ac">${esc(p ? p.name : t.common.removedAccount)}</span>
    </button>${P.chat ? `<button type="button" class="term" data-chat="${esc(e.path)}" title="${esc(t.widget.chatProject)}" aria-label="${esc(t.widget.chatProject)}"${ok && p ? '' : ' disabled'}>💬</button>` : ''}<button type="button" class="term" data-term="${esc(e.path)}" title="${esc(t.common.terminalTitle)}" aria-label="${esc(t.common.terminal)}"${ok && p ? '' : ' disabled'}>&gt;_</button></div>${warn}`;
}

function renderProjects(): void {
  el.classList.toggle('open', open);
  const entries = F?.entries ?? [];
  projBtn.innerHTML = `<span class="ico">📁</span><span class="cc">${F ? entries.length : ''}</span>`;
  projBtn.title = `${t.widget.projects} — ${t.widget.projectsTitle}`;
  if (!open) {
    projEl.innerHTML = '';
    projEl.hidden = true;
    fit();
    return;
  }
  projEl.hidden = false;
  const tree = projEl.querySelector('.tree');
  const scroll = tree ? tree.scrollTop : 0;
  const loc = locale();
  const favs = loadFavs();
  const sorted = [...entries].sort(
    (a, b) => Number(isFav(favs, b.path)) - Number(isFav(favs, a.path)) || a.name.localeCompare(b.name, loc, { sensitivity: 'base' }),
  );
  const cats = loadCats();
  const projCats = loadProjCats();
  const favList = sorted.filter((e) => isFav(favs, e.path));
  const favSection = favList.length
    ? `<div class="fav-sec"><div class="fav-lbl">★ ${t.categories.favorites}</div><div class="items">${favList.map(item).join('')}</div></div>`
    : '';
  let body: string;
  if (!sorted.length) body = `<div class="row empty">${F ? t.widget.noProjects : '…'}</div>`;
  else if (!cats.length) body = sorted.map(item).join('');
  else {
    const groups = new Map<string, EntryView[]>([...cats.map((c): [string, EntryView[]] => [c, []]), [NONE, []]]);
    for (const e of sorted) groups.get(categoryIn(cats, projCats, e.path) || NONE)?.push(e);
    body =
      favSection +
      [...groups]
        .filter(([, list]) => list.length)
        .map(([cat, list]) => {
          const on = unfolded.has(cat);
          const label = cat === NONE ? t.categories.uncategorized : esc(cat);
          return `<button type="button" class="cat${on ? ' on' : ''}" data-cat="${esc(cat)}">
            <span class="chev">▸</span><span class="ic">${on ? '📂' : '📁'}</span>${label} <span class="cc">${list.length}</span></button>
          ${on ? `<div class="items">${list.map(item).join('')}</div>` : ''}`;
        })
        .join('');
  }
  projEl.innerHTML = `<div class="tree">${body}</div>`;
  const nt = projEl.querySelector('.tree');
  if (nt) nt.scrollTop = scroll;
  fit();
}

async function loadFolders(): Promise<void> {
  F = await commands.foldersGet().catch(() => F);
  renderProjects();
}

async function openProject(path: string): Promise<void> {
  const e = F?.entries.find((x) => x.path === path);
  if (!e?.exists || e.missing || busy) return;
  if (warned?.path !== path) {
    const issues = await foldersCheck(path);
    if (issues.length) {
      warned = { path, issues };
      return renderProjects();
    }
  }
  warned = null;
  busy = path;
  renderProjects();
  await commands.foldersOpen(path).catch(() => null);
  busy = '';
  open = false;
  renderProjects();
}

chatBtn.addEventListener('click', () => void commands.chatOpen(true));
projBtn.addEventListener('click', () => {
  open = !open;
  warned = null;
  if (open) void loadFolders();
  else renderProjects();
});
// Close the projects drawer and restore normal transparency when clicking outside or pressing Esc.
window.addEventListener('blur', () => {
  if (!open) return;
  open = false;
  warned = null;
  renderProjects();
});
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && open) {
    open = false;
    warned = null;
    renderProjects();
  }
});
projEl.addEventListener('click', (ev) => {
  const b = (ev.target as Element).closest<HTMLButtonElement>('button');
  if (!b) return;
  const ds = b.dataset;
  if (ds.cat !== undefined) {
    if (unfolded.has(ds.cat)) unfolded.delete(ds.cat);
    else unfolded.add(ds.cat);
    localStorage.setItem('vertice:wcats', JSON.stringify([...unfolded]));
    renderProjects();
  } else if (ds.open) void openProject(ds.open);
  else if (ds.chat) {
    // The chat reads the project from there, also if it is already open.
    saveChatPrefs({ ...loadChatPrefs(), project: ds.chat });
    void commands.chatOpen(false);
  } else if (ds.term) void commands.foldersTerminal(ds.term).catch(() => null);
});
// The panel changes the categories (or the list) in its own window: follow it while unfolded.
// The panel changes the widget's options the same way.
function applyTheme(): void {
  const th = localStorage.getItem('theme') ?? 'auto';
  if (th === 'dark' || th === 'light') document.documentElement.setAttribute('data-theme', th);
  else document.documentElement.removeAttribute('data-theme');
}

window.addEventListener('storage', (ev) => {
  if (ev.key === 'theme') {
    applyTheme();
  } else if (ev.key === WIDGET_PREFS_KEY) {
    if (last) render(last);
  } else if (open && (ev.key === CATS_KEY || ev.key === PROJ_CATS_KEY || ev.key === FAVS_KEY)) renderProjects();
});

toolsEl.addEventListener('click', (ev) => {
  const b = (ev.target as Element).closest<HTMLButtonElement>('button[data-cycle]');
  if (!b || !last) return;
  const tool = b.dataset.cycle as 'claude' | 'codex';
  const list = last.providers[tool].profiles;
  if (list.length < 2) return;
  const curId = P.accounts[tool] ?? list.find((a) => a.active)?.id ?? list[0]?.id ?? '';
  const idx = list.findIndex((a) => a.id === curId);
  const next = list[(idx + 1) % list.length];
  if (!next) return;
  P = { ...P, accounts: { ...P.accounts, [tool]: next.id } };
  saveWidgetPrefs(P);
  void commands.widgetAccountsSet(P.accounts);
  render(last);
});

// Drag to move, double-click for the panel, right-click for the menu.
let down: { x: number; y: number } | null = null;
el.addEventListener('mousedown', (e) => {
  if (e.button === 0 && !(e.target as Element).closest('.tree, .acct-btn')) down = { x: e.screenX, y: e.screenY };
});
el.addEventListener('mousemove', (e) => {
  if (!down || !(e.buttons & 1)) {
    down = null;
    return;
  }
  if (Math.abs(e.screenX - down.x) + Math.abs(e.screenY - down.y) > 3) {
    down = null;
    void startDrag();
  }
});
el.addEventListener('mouseup', () => (down = null));
el.addEventListener('dblclick', (e) => {
  if (!(e.target as Element).closest('#proj, .side, .acct-btn')) void commands.openPanel();
});
el.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  void commands.widgetMenu();
});

let last: AppState | null = null;
const show = (s: AppState) => {
  last = s;
  render(s);
};
applyTheme();
applyTexts();
void commands.widgetAccountsSet(P.accounts).catch(() => null);
void onState(show);
void commands.stateGet().then(show);
setInterval(() => last && render(last), 60000);
