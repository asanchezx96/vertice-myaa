// Estimated cost from list API prices (src-tauri/prices.json, also used by the backend for
// the weekly summary; the panel gets the table inside the state as `prices`). It is what those
// tokens would cost through the API: with a subscription (Max, Plus, Pro…) you do not pay
// per token, so it is a reference to compare with.
import type { Counts, PriceRow, PriceTable } from './api';
import { locale } from './i18n';
import type { Agg } from './usage';

type Row = Omit<PriceRow, 're'> & { re: RegExp };
export interface Cost {
  usd: number;
  /** Tokens of models without a known price (not in `usd`). */
  unpriced: number;
}

let table: Row[] = [];
let date = '';
const cache = new Map<string, Row | null>();

/** "Gemini 4 Neon (Medium)" → "gemini-4-neon"; "claude-opus-4-6-thinking" stays matchable. */
export const norm = (m: string): string =>
  m
    .toLowerCase()
    .replace(/\(.*?\)/g, '')
    .trim()
    .replace(/[\s._]+/g, '-');

export function setTable(p: PriceTable | null | undefined): void {
  if (!p || p.date + String(p.models.length) === date + String(table.length)) return;
  table = p.models.map((m) => ({ ...m, re: new RegExp(m.re) }));
  date = p.date;
  cache.clear();
}

/** Price row of a model (USD per million tokens), or null if it has none. */
export function price(model: string): Row | null {
  let p = cache.get(model);
  if (p === undefined) {
    const n = norm(model);
    p = table.find((t) => t.re.test(n)) ?? null;
    cache.set(model, p);
  }
  return p;
}

/** USD for one row of a model; null when the model has no known price. */
export function cost(model: string, r: Counts): number | null {
  const p = price(model);
  if (!p) return null;
  return (r.in * p.i + r.out * p.o + r.cr * p.cr + r.cw * p.cw) / 1e6;
}

/** Cost of { model: counts }. */
export function modelsCost(models: Partial<Record<string, Counts>> | null | undefined, acc: Cost = { usd: 0, unpriced: 0 }): Cost {
  for (const [m, r] of Object.entries(models ?? {})) {
    if (!r) continue;
    const c = cost(m, r);
    if (c == null) acc.unpriced += r.in + r.out + r.cr + r.cw;
    else acc.usd += c;
  }
  return acc;
}

/** Cost of an agg over some days. */
export function aggCost(agg: Agg | null | undefined, days: readonly string[]): Cost {
  const acc = { usd: 0, unpriced: 0 };
  if (agg) for (const d of days) modelsCost(agg[d], acc);
  return acc;
}

const fmts = new Map<string, { small: Intl.NumberFormat; big: Intl.NumberFormat }>();
/** "$1.23", "1,23 US$"; whole dollars from 1000. */
export function fmtUsd(v: number | null | undefined): string {
  if (v == null) return '—';
  const loc = locale();
  let f = fmts.get(loc);
  if (!f) {
    f = {
      small: new Intl.NumberFormat(loc, { style: 'currency', currency: 'USD', maximumFractionDigits: 2, minimumFractionDigits: 2 }),
      big: new Intl.NumberFormat(loc, { style: 'currency', currency: 'USD', maximumFractionDigits: 0 }),
    };
    fmts.set(loc, f);
  }
  return v >= 1000 ? f.big.format(v) : f.small.format(v);
}
