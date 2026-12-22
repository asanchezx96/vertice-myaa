// What the floating widget shows and how: set in the panel (Settings), read by the widget.
// Kept in localStorage, which every window of the app shares; the widget follows changes live.

export const TOOLS = ['claude', 'codex', 'gemini'] as const;
export type Tool = (typeof TOOLS)[number];

/** columns: one column per tool; rows: one line per tool (wide and short). */
export type WidgetLayout = 'columns' | 'rows';

export interface WidgetPrefs {
  layout: WidgetLayout;
  /** Tools in display order. */
  order: Tool[];
  hidden: Tool[];
  /** Limits as bars, as plain percentages, or not at all. */
  limits: 'bars' | 'text' | 'off';
  /** The weekly limit next to the 5-hour one. */
  week: boolean;
  /** 14-day usage chart. */
  chart: boolean;
  /** Today's tokens. */
  today: boolean;
  /** Time until the limit resets. */
  reset: boolean;
  /** Projects button (opens a project with its account). */
  projects: boolean;
  /** Chat button (questions to an agent about a project). */
  chat: boolean;
  /** Account id pinned per tool (omitted = automatic, most recently used). */
  accounts: Partial<Record<'claude' | 'codex', string>>;
  /** Idle opacity when not hovered (0.25 to 1.0). */
  opacity: number;
  /** Width the user gave each layout by dragging an edge, in pixels (omitted = automatic). */
  widths: Partial<Record<WidgetLayout, number>>;
}

export const WIDGET_PREFS_KEY = 'vertice:widgetPrefs';

export const DEFAULT_PREFS: WidgetPrefs = {
  layout: 'columns',
  order: [...TOOLS],
  hidden: [],
  limits: 'bars',
  week: true,
  chart: true,
  today: true,
  reset: true,
  projects: true,
  chat: true,
  accounts: {},
  opacity: 0.72,
  widths: {},
};

const isTool = (x: unknown): x is Tool => typeof x === 'string' && (TOOLS as readonly string[]).includes(x);

/** Reads the preferences; anything missing or invalid takes its default. */
export function loadWidgetPrefs(): WidgetPrefs {
  let v: Partial<Record<keyof WidgetPrefs, unknown>> = {};
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(WIDGET_PREFS_KEY) ?? '{}');
    if (raw && typeof raw === 'object' && !Array.isArray(raw)) v = raw;
  } catch {
    /* defaults */
  }
  const d = DEFAULT_PREFS;
  const bool = (k: 'week' | 'chart' | 'today' | 'reset' | 'projects' | 'chat') => (typeof v[k] === 'boolean' ? v[k] : d[k]);
  // Every tool once, in the saved order, the ones it lacks at the end.
  const saved = Array.isArray(v.order) ? v.order.filter(isTool) : [];
  const order = [...new Set([...saved, ...TOOLS])];
  const accounts: Partial<Record<'claude' | 'codex', string>> = {};
  if (v.accounts && typeof v.accounts === 'object' && !Array.isArray(v.accounts)) {
    const rawAcc = v.accounts as Record<string, unknown>;
    if (typeof rawAcc.claude === 'string') accounts.claude = rawAcc.claude;
    if (typeof rawAcc.codex === 'string') accounts.codex = rawAcc.codex;
  }
  const widths: WidgetPrefs['widths'] = {};
  if (v.widths && typeof v.widths === 'object' && !Array.isArray(v.widths)) {
    const raw = v.widths as Record<string, unknown>;
    for (const k of ['columns', 'rows'] as const) {
      const w = raw[k];
      if (typeof w === 'number' && Number.isFinite(w) && w > 0) widths[k] = Math.round(w);
    }
  }
  const rawOp = typeof v.opacity === 'number' && Number.isFinite(v.opacity) ? v.opacity : d.opacity;
  const opacity = Math.round(Math.min(1, Math.max(0.25, rawOp)) * 100) / 100;
  return {
    layout: v.layout === 'rows' ? 'rows' : 'columns',
    order,
    hidden: Array.isArray(v.hidden) ? [...new Set(v.hidden.filter(isTool))] : [],
    limits: v.limits === 'text' || v.limits === 'off' ? v.limits : 'bars',
    week: bool('week'),
    chart: bool('chart'),
    today: bool('today'),
    reset: bool('reset'),
    projects: bool('projects'),
    chat: bool('chat'),
    accounts,
    opacity,
    widths,
  };
}

export function saveWidgetPrefs(p: WidgetPrefs): void {
  localStorage.setItem(WIDGET_PREFS_KEY, JSON.stringify(p));
}

/** The preferences with another width for the current layout; without it, automatic again. */
export function withWidth(p: WidgetPrefs, width?: number): WidgetPrefs {
  const widths = { ...p.widths };
  if (width === undefined) Reflect.deleteProperty(widths, p.layout);
  else widths[p.layout] = Math.round(width);
  return { ...p, widths };
}

/** Moves `tool` one place up (-1) or down (+1) in the order. */
export function moveTool(p: WidgetPrefs, tool: Tool, dir: -1 | 1): WidgetPrefs {
  const order = [...p.order];
  const i = order.indexOf(tool);
  const j = i + dir;
  if (i < 0 || j < 0 || j >= order.length) return p;
  [order[i], order[j]] = [order[j] as Tool, order[i] as Tool];
  return { ...p, order };
}
