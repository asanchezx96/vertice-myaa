import { beforeEach, describe, expect, it } from 'vitest';

import { DEFAULT_PREFS, loadWidgetPrefs, moveTool, saveWidgetPrefs, WIDGET_PREFS_KEY, withWidth } from './widgetPrefs';

describe('widget preferences', () => {
  beforeEach(() => localStorage.clear());

  it('defaults when nothing or garbage is saved', () => {
    expect(loadWidgetPrefs()).toEqual(DEFAULT_PREFS);
    localStorage.setItem(WIDGET_PREFS_KEY, '{not json');
    expect(loadWidgetPrefs()).toEqual(DEFAULT_PREFS);
  });

  it('keeps every tool once, saved order first', () => {
    localStorage.setItem(
      WIDGET_PREFS_KEY,
      JSON.stringify({ order: ['gemini', 'gemini', 'x'], hidden: ['codex', 'y'], layout: 'rows', chart: false }),
    );
    const p = loadWidgetPrefs();
    expect(p.order).toEqual(['gemini', 'claude', 'codex']);
    expect(p.hidden).toEqual(['codex']);
    expect(p.layout).toBe('rows');
    expect(p.chart).toBe(false);
    expect(p.week).toBe(true);
  });

  it('remembers a width for each layout', () => {
    const p = withWidth(DEFAULT_PREFS, 420.4);
    saveWidgetPrefs(withWidth({ ...p, layout: 'rows' }, 300));
    expect(loadWidgetPrefs().widths).toEqual({ columns: 420, rows: 300 });
    saveWidgetPrefs(withWidth(loadWidgetPrefs()));
    expect(loadWidgetPrefs().widths).toEqual({ columns: 420 });
    localStorage.setItem(WIDGET_PREFS_KEY, JSON.stringify({ widths: { columns: 'x', rows: -5, other: 9 } }));
    expect(loadWidgetPrefs().widths).toEqual({});
  });

  it('moves a tool and round-trips', () => {
    const p = moveTool(DEFAULT_PREFS, 'gemini', -1);
    expect(p.order).toEqual(['claude', 'gemini', 'codex']);
    expect(moveTool(p, 'claude', -1)).toBe(p);
    saveWidgetPrefs(p);
    expect(loadWidgetPrefs().order).toEqual(['claude', 'gemini', 'codex']);
  });
});
