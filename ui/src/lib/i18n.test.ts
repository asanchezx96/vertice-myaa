import { afterEach, describe, expect, it } from 'vitest';
import { lookup, setLang, t } from './i18n';
import { en } from './i18n/en';
import { es } from './i18n/es';
import chat from '../../chat.html?raw';
import index from '../../index.html?raw';
import launcher from '../../launcher.html?raw';
import widget from '../../widget.html?raw';

/** Every path of a catalog, with the kind of value found there. */
function shape(v: unknown, path = ''): string[] {
  if (Array.isArray(v)) return [`${path}:array${v.length}`];
  if (v && typeof v === 'object') return Object.entries(v).flatMap(([k, x]) => shape(x, path ? `${path}.${k}` : k));
  return [`${path}:${typeof v}${typeof v === 'function' ? (v as () => unknown).length : ''}`];
}

const PAGES = { 'index.html': index, 'widget.html': widget, 'launcher.html': launcher, 'chat.html': chat };
const keysIn = (html: string) => [...html.matchAll(/data-i18n(?:-[a-z-]+)?="([^"]+)"/g)].map((m) => m[1] ?? '');

describe('catalogs', () => {
  it('Spanish has exactly the texts English has, with the same arguments', () => {
    expect(shape(es)).toEqual(shape(en));
  });

  it.each(Object.entries(PAGES))('every text named in %s exists', (file, html) => {
    for (const key of keysIn(html)) {
      expect(lookup(key, en), `${file}: ${key}`).toBeTypeOf('string');
      expect(lookup(key, es), `${file}: ${key}`).toBeTypeOf('string');
    }
  });

  it('finds the marked texts of the panel', () => {
    expect(keysIn(index).length).toBeGreaterThan(50);
  });

  it('no text is left empty', () => {
    for (const s of [...shape(en), ...shape(es)]) expect(s).not.toMatch(/:undefined$/);
    expect(Object.values(en.views).every((v) => v.title && v.subtitle)).toBe(true);
  });
});

describe('switching', () => {
  afterEach(() => setLang('en'));

  it('changes the live texts and the marked elements', () => {
    document.body.innerHTML = '<b data-i18n="common.today"></b><i data-i18n-title="common.cancel"></i>';
    setLang('es');
    expect(t.common.today).toBe('Hoy');
    expect(document.querySelector('b')?.innerHTML).toBe('Hoy');
    expect(document.querySelector('i')?.getAttribute('title')).toBe('Cancelar');
    expect(document.documentElement.lang).toBe('es');
    expect(localStorage.getItem('lang')).toBe('es');
  });

  it('says whether it changed and treats anything else as English', () => {
    expect(setLang('es')).toBe(true);
    expect(setLang('es')).toBe(false);
    expect(setLang('fr')).toBe(true);
    expect(t).toBe(en);
  });
});
