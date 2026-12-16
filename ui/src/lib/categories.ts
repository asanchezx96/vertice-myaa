// Project categories and favorites: kept in localStorage, shared across panel, widget, and launcher.
// A project is keyed by its lowercased path.

export const CATS_KEY = 'vertice:cats';
export const PROJ_CATS_KEY = 'vertice:projCats';
export const FAVS_KEY = 'vertice:favs';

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

export function loadFavs(): Set<string> {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(FAVS_KEY) ?? '[]');
    return new Set(Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string').map(pathKey) : []);
  } catch {
    return new Set();
  }
}

export function saveFavs(favs: Set<string>): void {
  localStorage.setItem(FAVS_KEY, JSON.stringify([...favs]));
}

export const pathKey = (p: string): string => p.toLowerCase();

export function isFav(favs: Set<string>, path: string): boolean {
  return favs.has(pathKey(path));
}

export function toggleFavInStorage(path: string): Set<string> {
  const favs = loadFavs();
  const k = pathKey(path);
  if (favs.has(k)) favs.delete(k);
  else favs.add(k);
  saveFavs(favs);
  return favs;
}

/** The category of `path`, or '' when it has none (or its category was removed). */
export function categoryIn(categories: string[], projCats: Record<string, string>, path: string): string {
  const c = projCats[pathKey(path)];
  return c && categories.includes(c) ? c : '';
}

/** Assigns a category to `path` (creating the category if it does not exist yet). */
export function setProjectCategory(path: string, catName: string, loc = 'en'): void {
  const name = catName.trim();
  const cats = loadCats();
  const projCats = loadProjCats();
  const k = pathKey(path);
  if (!name) {
    Reflect.deleteProperty(projCats, k);
  } else {
    let canonical = cats.find((x) => x.toLowerCase() === name.toLowerCase());
    if (!canonical) {
      cats.push(name);
      cats.sort((a, b) => a.localeCompare(b, loc, { sensitivity: 'base' }));
      canonical = name;
      localStorage.setItem(CATS_KEY, JSON.stringify(cats));
    }
    projCats[k] = canonical;
  }
  localStorage.setItem(PROJ_CATS_KEY, JSON.stringify(projCats));
}
