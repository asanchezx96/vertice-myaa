// Token counts of the usage history (see Summary in bindings.ts).
import type { Counts } from './api';

/** { day: { model: counts } } */
export type Agg = Partial<Record<string, Partial<Record<string, Counts>>>>;

/** What "Tokens" counts: everything, or only text sent and received ("io", no cache). */
export type Metric = 'all' | 'io';

export const zero = (): Counts => ({ in: 0, out: 0, cr: 0, cw: 0, n: 0 });

export function addCounts(t: Counts, r: Counts): Counts {
  t.in += r.in;
  t.out += r.out;
  t.cr += r.cr;
  t.cw += r.cw;
  t.n += r.n;
  return t;
}

export const tokTotal = (r: Counts, metric: Metric): number => (metric === 'io' ? r.in + r.out : r.in + r.out + r.cr + r.cw);

/** Totals of an agg over some days (all models). */
export function sumRange(agg: Agg | null | undefined, days: readonly string[]): Counts {
  const t = zero();
  if (!agg) return t;
  for (const d of days) {
    for (const r of Object.values(agg[d] ?? {})) if (r) addCounts(t, r);
  }
  return t;
}

/** Whether `path` is `base` or inside it (Windows paths, any case). */
export function within(path: string, base: string): boolean {
  const a = path.toLowerCase();
  const b = base.toLowerCase().replace(/\\+$/, '');
  return a === b || a.startsWith(`${b}\\`);
}

/** Input + output tokens of each day (the widget's trend line). */
export const dailyIo = (agg: Agg | null | undefined, days: readonly string[]): number[] =>
  days.map((d) => Object.values(agg?.[d] ?? {}).reduce((n, r) => n + (r ? r.in + r.out : 0), 0));
