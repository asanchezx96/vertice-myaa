// Project categories: kept by the panel in localStorage, which every window of the app shares
// (the widget reads them too). A project is keyed by its lowercased path.

export const CATS_KEY = 'vertice:cats';
export const PROJ_CATS_KEY = 'vertice:projCats';

export function loadCats(): string[] {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(CATS_KEY) ?? '[]');
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string' && x.trim().length > 0) : [];
  } catch {
    return [];
  }
}

export function loadProjCats(): Record<string, string> {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(PROJ_CATS_KEY) ?? '{}');
    if (!v || typeof v !== 'object' || Array.isArray(v)) return {};
    const out: Record<string, string> = {};
    for (const [k, val] of Object.entries(v as Record<string, unknown>)) {
      if (typeof val === 'string' && val.trim()) out[k] = val;
    }
    return out;
  } catch {
    return {};
  }
}

export const pathKey = (p: string): string => p.toLowerCase();

/** The category of `path`, or '' when it has none (or its category was removed). */
export function categoryIn(categories: string[], projCats: Record<string, string>, path: string): string {
  const c = projCats[pathKey(path)];
  return c && categories.includes(c) ? c : '';
}
