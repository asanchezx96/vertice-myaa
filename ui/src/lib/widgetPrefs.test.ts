import { beforeEach, describe, expect, it } from 'vitest';

import { DEFAULT_PREFS, loadWidgetPrefs, moveTool, saveWidgetPrefs, WIDGET_PREFS_KEY } from './widgetPrefs';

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

  it('moves a tool and round-trips', () => {
    const p = moveTool(DEFAULT_PREFS, 'gemini', -1);
    expect(p.order).toEqual(['claude', 'gemini', 'codex']);
    expect(moveTool(p, 'claude', -1)).toBe(p);
    saveWidgetPrefs(p);
    expect(loadWidgetPrefs().order).toEqual(['claude', 'gemini', 'codex']);
  });
});
