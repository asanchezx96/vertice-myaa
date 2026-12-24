// Panel: shared state, constants and the HTML helpers the views use.
import type {
  Account,
  AppState,
  BackupView,
  Counts,
  DiagItem,
  EntryView,
  GitInfo,
  ProfileLive,
  ProjectMemory,
  SignIn,
  Suggestion,
  View,
} from '../lib/api';
import { baseName, esc, fmt, pct, prevDays, rel } from '../lib/format';
import { t } from '../lib/i18n';
import { aggCost, fmtUsd, type Cost } from '../lib/pricing';
import { addCounts, sumRange, tokTotal as tokTotalOf, within, zero, type Metric } from '../lib/usage';

export type Tool = 'claude' | 'codex' | 'gemini';
/** Stacking order in the charts (bottom first). */
export const ORDER: Tool[] = ['codex', 'claude', 'gemini'];
export const CARD_ORDER: Tool[] = ['claude', 'codex', 'gemini'];
export const NAMES: Record<Tool, string> = { claude: 'Claude', codex: 'Codex', gemini: 'Gemini' };

export const VIEWS = ['summary', 'usage', 'agents', 'accounts', 'folders', 'alerts', 'settings'] as const;
export type ViewName = (typeof VIEWS)[number];
export const isView = (v: string | undefined): v is ViewName => (VIEWS as readonly string[]).includes(v ?? '');

export type Theme = 'auto' | 'dark' | 'light';

/** What the user chose on the page (kept in localStorage where it should survive). */
export const ui = {
  view: ((v): ViewName => (isView(v) ? v : 'summary'))(localStorage.getItem('view') ?? undefined),
  subtabs: {
    usage: localStorage.getItem('subtab:usage') ?? 'overview',
    accounts: localStorage.getItem('subtab:accounts') ?? 'claude',
    folders: localStorage.getItem('subtab:folders') ?? 'mine',
    settings: localStorage.getItem('subtab:settings') ?? 'general',
  } as Record<string, string>,
  range: 7,
  metric: 'all' as Metric,
  expanded: {} as Record<string, boolean>,
  tech: localStorage.getItem('tech') === '1',
  theme: (localStorage.getItem('theme') ?? 'auto') as Theme,
  folderQuery: '',
  projGroup: localStorage.getItem('projGroup') === 'category' ? 'category' : 'project',
  allProjects: false,
  allSessions: false,
};

/** What came from the backend. */
export const data = {
  S: null as AppState | null,
  F: null as View | null,
  /** Suggested folders. */
  SG: [] as Suggestion[],
  /** Git status by folder path. */
  GIT: {} as Partial<Record<string, GitInfo>>,
  B: null as BackupView | null,
  /** The programs Vértice works with, for the start guide. */
  P: null as DiagItem[] | null,
  /** Context files by folder path. */
  MEM: {} as Partial<Record<string, ProjectMemory>>,
};

/** The element for a selector; the panel's own markup always has it. */
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element type
export function $<T extends Element = HTMLElement>(s: string): T {
  const el = document.querySelector<T>(s);
  if (!el) throw new Error(`Missing element ${s}`);
  return el;
}
export const $$ = <T extends Element = HTMLElement>(s: string): NodeListOf<T> => document.querySelectorAll<T>(s);

export const viewTitle = (v: ViewName): string => t.views[v].title;
export const viewSubtitle = (v: ViewName): string => t.views[v].subtitle;

/** Tokens of a row, as the chosen metric counts them. */
export const tokTotal = (r: Counts): number => tokTotalOf(r, ui.metric);

/** A "?" that shows `txt` on hover or focus. */
export const help = (txt: string): string => `<span class="help" tabindex="0" data-help="${esc(txt)}">?</span>`;

/** ▲ 12% / ▼ 5% against the previous period. */
export function deltaHtml(cur: number, prev: number, n: number): string {
  const what = n === 1 ? t.delta.yesterday : t.delta.previousDays(n);
  if (!prev) return cur ? `<span class="delta muted" title="${esc(t.delta.noActivityIn(what))}">${t.delta.new}</span>` : '';
  const d = Math.round((cur / prev - 1) * 100);
  const how = d > 0 ? t.delta.more(what) : d < 0 ? t.delta.less(what) : t.delta.same(what);
  return `<span class="delta ${d > 0 ? 'up' : d < 0 ? 'down' : ''}" title="${esc(how)}">${d > 0 ? '▲' : d < 0 ? '▼' : '='} ${pct(Math.abs(d))}</span>`;
}

/** Share of the input read from cache. */
export function cacheHtml(r: Counts): string {
  const base = r.in + r.cr + r.cw;
  if (!base) return '<span class="muted">—</span>';
  const p = Math.round((r.cr / base) * 100);
  return `<span class="${p < 50 ? 'low-cache' : ''}" title="${esc(t.cost.cacheShare)}">${pct(p)}</span>`;
}

/** "≈ $1.23", with a mark when some tokens have no known price. */
export function usdHtml(c: Cost): string {
  if (!c.usd && c.unpriced) return `<span class="muted" title="${esc(t.cost.noPublicPrice)}">—</span>`;
  const title = c.unpriced ? ` title="${esc(t.cost.excludesUnpriced(fmt(c.unpriced)))}"` : '';
  return `<span class="usd"${title}>≈ ${fmtUsd(c.usd)}${c.unpriced ? '*' : ''}</span>`;
}

/** The tool's history could not be read. */
export function formatWarn(tool: Tool): string {
  const e = data.S?.usageErrors[tool];
  return e ? `<div class="fmt-warn" title="${esc(e)}">⚠ ${esc(e)}</div>` : '';
}

/** "read 20 min ago" when the limits are older than 15 min. */
export const stale = (l: Pick<ProfileLive, 'fetchedAt'> | null | undefined): string =>
  l?.fetchedAt && Date.now() - l.fetchedAt > 15 * 60e3
    ? `<span class="note" title="${esc(t.cost.limitsUpdate)}">${esc(t.cost.readAgo(rel(l.fetchedAt)))}</span>`
    : '';

/** The added entry that contains `path` (direct folder or a `.code-workspace` listing it). */
export function ownerOf(path: string): EntryView | null {
  let best: EntryView | null = null;
  let bestLen = -1;
  let bestDirect = false;
  for (const e of data.F?.entries ?? []) {
    if (within(path, e.path)) {
      const len = e.path.length;
      if (len > bestLen || (len === bestLen && !bestDirect)) {
        best = e;
        bestLen = len;
        bestDirect = true;
      }
    } else if (e.workspaceFolders.length) {
      for (const wf of e.workspaceFolders) {
        if (within(path, wf) && wf.length > bestLen) {
          best = e;
          bestLen = wf.length;
          bestDirect = false;
        }
      }
    }
  }
  return best;
}

export interface ProjectRow extends Cost {
  path: string;
  name: string;
  tools: { claude: number; codex: number };
  tok: number;
  cnt: Counts;
  /** Tokens in the period before (only for periods up to 45 days). */
  prev: number;
}

/** Usage by project folder over some days, most expensive first. */
export function projectRows(days: string[]): ProjectRow[] {
  const prev = prevDays(days.length);
  const rows: ProjectRow[] = [];
  for (const [path, tools] of Object.entries(data.S?.usage?.projects ?? {})) {
    const r: ProjectRow = { path, name: baseName(path), tools: { claude: 0, codex: 0 }, tok: 0, usd: 0, unpriced: 0, cnt: zero(), prev: 0 };
    for (const tool of ['claude', 'codex'] as const) {
      const agg = tools[tool];
      const sum = sumRange(agg, days);
      const tok = tokTotal(sum);
      const c = aggCost(agg, days);
      r.tools[tool] = tok;
      r.tok += tok;
      r.usd += c.usd;
      r.unpriced += c.unpriced;
      addCounts(r.cnt, sum);
      if (days.length <= 45) r.prev += tokTotal(sumRange(agg, prev));
    }
    if (r.tok) rows.push(r);
  }
  return rows.sort((a, b) => b.usd - a.usd || b.tok - a.tok);
}

/** Signed in with an API key or through a cloud provider: no plan limits, each use is charged. */
export const paysPerUse = (a: { signIn: SignIn }): boolean => a.signIn === 'key' || a.signIn === 'cloud';

/** Label of the button that fixes a row of the system check or of the start guide (`DiagItem.action`). */
export function fixLabel(action: string): string {
  const d = t.dialogs;
  if (action === 'extension-install') return d.install;
  if (action === 'extension-update') return d.update;
  if (action === 'windows-vars') return d.openVars;
  return action.startsWith('get-') ? d.get : '';
}

/** An account with its own Claude or Codex sign-in place that is not signed in. */
export const needsLogin = (acc: Account): boolean => (['claude', 'codex'] as const).some((k) => acc[k].own && !acc[k].signedIn);

export function toast(msg: string): void {
  const el = document.createElement('div');
  el.className = 'toast';
  el.textContent = msg;
  document.body.appendChild(el);
  setTimeout(() => el.remove(), 3800);
}

/**
 * Shows the dialog with this form content. `onOk` runs with the form data and the value of
 * the button pressed, unless it was "cancel".
 */
export function dialog(html: string, onOk?: (fd: FormData, value: string) => unknown): void {
  const d = $<HTMLDialogElement>('#dlg');
  const f = $<HTMLFormElement>('#dlgForm');
  f.innerHTML = html;
  for (const btn of f.querySelectorAll<HTMLButtonElement>('button[value="cancel"]')) {
    btn.type = 'button';
    btn.addEventListener('click', () => d.close('cancel'));
  }
  f.onkeydown = (e) => {
    if (e.key !== 'Enter') return;
    const target = e.target as HTMLElement | null;
    if (target?.tagName === 'BUTTON' || target?.closest('.pick-list')) return;
    const primary = f.querySelector<HTMLButtonElement>('button.primary[value]:not([value="cancel"])');
    if (primary) {
      e.preventDefault();
      f.requestSubmit(primary);
    }
  };
  d.showModal();
  f.onsubmit = (e) => {
    const v = (e.submitter as HTMLButtonElement | null)?.value;
    if (v && v !== 'cancel' && onOk) void onOk(new FormData(f), v);
  };
}

/** A text field of a dialog's form. */
export const field = (fd: FormData, name: string): string => {
  const v = fd.get(name);
  return typeof v === 'string' ? v : '';
};

export function applyTheme(theme: string | undefined): void {
  ui.theme = theme === 'dark' || theme === 'light' ? theme : 'auto';
  localStorage.setItem('theme', ui.theme);
  if (ui.theme === 'auto') document.documentElement.removeAttribute('data-theme');
  else document.documentElement.setAttribute('data-theme', ui.theme);
}
