// Interface language (English / Spanish).
// The choice lives in the backend (settings.json, see src-tauri/src/i18n.rs) so the tray,
// notifications and dialogs follow it too; it reaches the pages in the state as `lang`.
// localStorage keeps a copy only to paint the first frame in the right language.
import { en, type Messages } from './i18n/en';
import { es } from './i18n/es';

export type Lang = 'en' | 'es';

const CATALOGS: Record<Lang, Messages> = { en, es };
const ATTRS = ['title', 'aria-label', 'data-help', 'placeholder'] as const;

let current: Lang = localStorage.getItem('lang') === 'es' ? 'es' : 'en';

/** Texts of the current language. A live binding: always read it as `t.x`, never copy it. */
export let t: Messages = CATALOGS[current];

export const lang = (): Lang => current;
export const locale = (): string => t.locale;

/** The text at a dotted path ("page.nav"), or undefined if there is none. */
export function lookup(path: string, messages: Messages = t): string | undefined {
  let v: unknown = messages;
  for (const k of path.split('.')) {
    if (v === null || typeof v !== 'object') return undefined;
    v = (v as Record<string, unknown>)[k];
  }
  return typeof v === 'string' ? v : undefined;
}

/**
 * Fills every element marked with data-i18n (inner HTML) or data-i18n-<attr> (title,
 * aria-label, data-help → data-i18n-help, placeholder) with the text of the current language.
 */
export function apply(root: ParentNode = document): void {
  document.documentElement.lang = current;
  for (const el of root.querySelectorAll<HTMLElement>('[data-i18n]')) {
    const v = lookup(el.dataset.i18n ?? '');
    if (v !== undefined) el.innerHTML = v;
  }
  for (const a of ATTRS) {
    const key = `data-i18n-${a.replace(/^data-/, '')}`;
    for (const el of root.querySelectorAll(`[${key}]`)) {
      const v = lookup(el.getAttribute(key) ?? '');
      if (v !== undefined) el.setAttribute(a, v);
    }
  }
}

/** Switches the language. Returns true when it changed. */
export function setLang(next: string | null | undefined): boolean {
  const l: Lang = next === 'es' ? 'es' : 'en';
  if (l === current) return false;
  current = l;
  t = CATALOGS[l];
  localStorage.setItem('lang', l);
  apply();
  return true;
}
