// Formatting that follows the interface language, and small HTML helpers.
import { lang, locale, t } from './i18n';

/** Escapes text for HTML (content and attribute values). */
export const esc = (s: string | number | null | undefined): string =>
  String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c] ?? c);

const numFmts = new Map<string, { plain: Intl.NumberFormat; compact: Intl.NumberFormat }>();
function numFmt(loc: string) {
  let f = numFmts.get(loc);
  if (!f) {
    f = {
      plain: new Intl.NumberFormat(loc),
      compact: new Intl.NumberFormat(loc, { notation: 'compact', maximumFractionDigits: 1 }),
    };
    numFmts.set(loc, f);
  }
  return f;
}

/** 12345 → "12,345" / "12.345". */
export const num = (n: number): string => numFmt(locale()).plain.format(n);

/** 12 345 → "12K" / "12 mil"; Spanish says "mil M" for billions. */
export function fmt(n: number): string {
  if (Math.abs(n) < 10000) return num(Math.round(n));
  if (Math.abs(n) >= 1e9 && lang() === 'es') return `${(n / 1e9).toLocaleString('es-ES', { maximumFractionDigits: 2 })} mil M`;
  return numFmt(locale()).compact.format(n);
}

export const pct = (n: number): string => t.pct(n);
export const time = (ms: number): string => new Date(ms).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });

/** Local day as "YYYY-MM-DD" (the key of the usage history). */
export const dayKey = (d: Date): string =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/** The last `n` days, oldest first, ending today. */
export function lastDays(n: number, today: Date = new Date()): string[] {
  const out: string[] = [];
  for (let i = n - 1; i >= 0; i--) {
    const x = new Date(today);
    x.setDate(today.getDate() - i);
    out.push(dayKey(x));
  }
  return out;
}

/** The `n` days before the last `n`. */
export const prevDays = (n: number, today?: Date): string[] => lastDays(2 * n, today).slice(0, n);

/** A length of time: "45 s", "12 min", "3 h 5 min", "2 d 4 h". */
export function span(seconds: number): string {
  const a = Math.abs(seconds);
  if (a < 60) return `${a} s`;
  if (a < 3600) return `${Math.round(a / 60)} min`;
  if (a < 86400) return `${Math.floor(a / 3600)} h ${Math.round((a % 3600) / 60)} min`;
  return `${Math.floor(a / 86400)} d ${Math.round((a % 86400) / 3600)} h`;
}

/** "in 3 h 5 min" / "12 min ago". */
export function rel(ms: number, now: number = Date.now()): string {
  const s = Math.round((ms - now) / 1000);
  return s >= 0 ? t.time.in(span(s)) : t.time.ago(span(s));
}

/** A duration in ms, rounded up to the minute: "45 min", "3 h 5 min", "2 d 4 h". */
export function durTxt(ms: number): string {
  const m = Math.ceil(Math.max(0, ms) / 60e3);
  if (m >= 1440) return `${Math.floor(m / 1440)} d ${Math.floor((m % 1440) / 60)} h`;
  if (m >= 60) return `${Math.floor(m / 60)} h ${m % 60} min`;
  return `${m} min`;
}

/** Last part of a Windows path ("C:\\work\\app" → "app"). */
export const baseName = (path: string): string => path.split('\\').filter(Boolean).pop() ?? path;

/** The value of a CSS custom property of the page (--claude, --grid…). */
export const cssVar = (k: string): string => getComputedStyle(document.documentElement).getPropertyValue(`--${k}`).trim();
