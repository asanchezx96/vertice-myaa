import { describe, expect, it } from 'vitest';
import { dailyIo, sumRange, tokTotal, within, type Agg } from './usage';

const c = (n: number) => ({ in: n, out: n, cr: 10 * n, cw: n, n: 1 });
const agg: Agg = {
  '2026-01-01': { opus: c(1), sonnet: c(2) },
  '2026-01-02': { opus: c(3) },
};

describe('counts', () => {
  it('adds the chosen days over every model', () => {
    expect(sumRange(agg, ['2026-01-01', '2026-01-02', '2026-01-03'])).toEqual({ in: 6, out: 6, cr: 60, cw: 6, n: 3 });
    expect(sumRange(null, ['2026-01-01']).n).toBe(0);
  });

  it('counts cache only in the "all" metric', () => {
    expect(tokTotal(c(1), 'all')).toBe(13);
    expect(tokTotal(c(1), 'io')).toBe(2);
  });

  it('gives the daily input + output', () => {
    expect(dailyIo(agg, ['2026-01-01', '2026-01-02', '2026-01-03'])).toEqual([6, 6, 0]);
  });
});

it('tells whether a path is inside a folder, ignoring case', () => {
  expect(within('C:\\Work\\App\\src', 'c:\\work\\app')).toBe(true);
  expect(within('C:\\work\\app', 'C:\\work\\app\\')).toBe(true);
  expect(within('C:\\work\\apple', 'C:\\work\\app')).toBe(false);
});
