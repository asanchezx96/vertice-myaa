// What the floating widget shows and how: set in the panel (Settings), read by the widget.
// Kept in localStorage, which every window of the app shares; the widget follows changes live.

export const TOOLS = ['claude', 'codex', 'gemini'] as const;
export type Tool = (typeof TOOLS)[number];

export interface WidgetPrefs {
  /** columns: one column per tool; rows: one line per tool (wide and short). */
  layout: 'columns' | 'rows';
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
  const bool = (k: 'week' | 'chart' | 'today' | 'reset' | 'projects') => (typeof v[k] === 'boolean' ? v[k] : d[k]);
  // Every tool once, in the saved order, the ones it lacks at the end.
  const saved = Array.isArray(v.order) ? v.order.filter(isTool) : [];
  const order = [...new Set([...saved, ...TOOLS])];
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
  };
}

export function saveWidgetPrefs(p: WidgetPrefs): void {
  localStorage.setItem(WIDGET_PREFS_KEY, JSON.stringify(p));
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
