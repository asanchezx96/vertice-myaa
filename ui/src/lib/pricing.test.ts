import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { setLang } from './i18n';
import { aggCost, cost, fmtUsd, modelsCost, norm, price, setTable } from './pricing';

beforeAll(() =>
  setTable({
    date: '2026-12-15',
    note: '',
    models: [
      { re: 'opus-5-5', i: 4, o: 20, cr: 0.2, cw: 5 },
      { re: 'opus-5', i: 5, o: 25, cr: 0.5, cw: 6.25 },
    ],
  }),
);
afterEach(() => setLang('en'));

describe('model names', () => {
  it('normalizes what the tools write', () => {
    expect(norm('Gemini 4 Neon (Medium)')).toBe('gemini-4-neon');
    expect(norm('claude_opus.5.5')).toBe('claude-opus-5-5');
  });

  it('takes the first pattern that matches', () => {
    expect(price('claude-opus-5-5')?.i).toBe(4);
    expect(price('claude-opus-5')?.i).toBe(5);
    expect(price('unknown-model')).toBeNull();
  });
});

describe('cost', () => {
  const r = { in: 1e6, out: 1e6, cr: 0, cw: 0, n: 1 };

  it('prices a row per million tokens', () => {
    expect(cost('claude-opus-5-5', r)).toBe(24);
    expect(cost('unknown', r)).toBeNull();
  });

  it('keeps tokens without a price apart', () => {
    expect(modelsCost({ 'claude-opus-5-5': r, unknown: r })).toEqual({ usd: 24, unpriced: 2e6 });
    expect(aggCost({ '2026-01-01': { 'claude-opus-5': r } }, ['2026-01-01', '2026-01-02'])).toEqual({ usd: 30, unpriced: 0 });
  });

  it('formats dollars by language', () => {
    expect(fmtUsd(8)).toBe('$8.00');
    expect(fmtUsd(1234.5)).toBe('$1,235');
    expect(fmtUsd(null)).toBe('—');
    setLang('es');
    expect(fmtUsd(0.05)).toBe('0,05\u00a0US$'); // Intl puts a no-break space
  });
});
