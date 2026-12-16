import { afterEach, describe, expect, it } from 'vitest';
import { baseName, durTxt, esc, fmt, lastDays, pct, prevDays, rel, span } from './format';
import { setLang } from './i18n';

afterEach(() => setLang('en'));

describe('days', () => {
  const today = new Date(2026, 0, 2); // 2 Jan 2026, local time

  it('lists the last days, oldest first, across a year change', () => {
    expect(lastDays(3, today)).toEqual(['2025-12-31', '2026-01-01', '2026-01-02']);
    expect(lastDays(1, today)).toEqual(['2026-01-02']);
  });

  it('gives the period before', () => {
    expect(prevDays(2, today)).toEqual(['2025-12-30', '2025-12-31']);
  });
});

describe('durations', () => {
  it('reads like a person would say it', () => {
    expect(span(45)).toBe('45 s');
    expect(span(-600)).toBe('10 min');
    expect(span(3 * 3600 + 300)).toBe('3 h 5 min');
    expect(span(2 * 86400 + 4 * 3600)).toBe('2 d 4 h');
    expect(durTxt(61 * 60e3)).toBe('1 h 1 min');
    expect(durTxt(-5)).toBe('0 min');
  });

  it('says before or after, in the interface language', () => {
    expect(rel(1_000_000 + 600e3, 1_000_000)).toBe('in 10 min');
    expect(rel(1_000_000 - 600e3, 1_000_000)).toBe('10 min ago');
    setLang('es');
    expect(rel(1_000_000 - 600e3, 1_000_000)).toBe('hace 10 min');
  });
});

describe('numbers', () => {
  it('formats by language', () => {
    expect(fmt(1234)).toBe('1,234');
    expect(fmt(53_100)).toBe('53.1K');
    expect(pct(81)).toBe('81%');
    setLang('es');
    expect(fmt(1234)).toBe('1234');
    expect(fmt(2_500_000_000)).toBe('2,5 mil M');
    expect(pct(81)).toBe('81 %');
  });
});

it('escapes HTML and takes the last part of a path', () => {
  expect(esc(`<a href="x">'&'</a>`)).toBe('&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;');
  expect(esc(null)).toBe('');
  expect(baseName('C:\\work\\app\\')).toBe('app');
});
