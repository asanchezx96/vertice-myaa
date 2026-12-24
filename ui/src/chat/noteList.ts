// The list of the user's notes (chat/notes.ts): the last ones changed and, under them, their
// folders, closed until they are wanted; while something is being looked for, only what has it.
import type { NoteItem } from '../lib/api';
import { esc, num, time } from '../lib/format';
import { match } from '../lib/fuzzy';
import { locale, t } from '../lib/i18n';

const RECENT = 5;
/** As many as anyone looks through. */
const FOUND_MAX = 60;

const CHEVRON = '<svg class="chev" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>';
const FOLDER =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M3.5 6.5a1.5 1.5 0 0 1 1.5-1.5h4l2 2.5h8a1.5 1.5 0 0 1 1.5 1.5v8.5a1.5 1.5 0 0 1-1.5 1.5H5a1.5 1.5 0 0 1-1.5-1.5z"/></svg>';
const SHEET = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 3.5h8l4 4v13H6zM14 3.5v4h4M9 12h6M9 16h4"/></svg>';

/** To find "café" by "cafe". */
const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

export const nameOf = (path: string): string => (path.split('/').at(-1) ?? path).replace(/\.(md|markdown|txt)$/i, '');

/** A name as it is read: "control_de_accesos" is "Control de accesos". */
export function readable(name: string): string {
  const s = name.replace(/_+/g, ' ').trim() || name;
  return name.includes('_') ? s.replace(/^\p{L}/u, (c) => c.toUpperCase()) : s;
}

/** Out of its folder, a "README" says nothing: it goes with the name of the folder. */
function titleOf(path: string): string {
  const own = readable(nameOf(path));
  const dir = path.split('/').at(-2);
  return dir && /^(readme|index|índice)$/i.test(own) ? `${readable(dir)} · ${own}` : own;
}

const placeOf = (path: string) => path.split('/').slice(0, -1).map(readable).join(' › ');

/** The day of a name that is a date ("23-12-2026" or "2026-12-23"), to go from the last to the first. */
function dayOf(name: string): string {
  const d = /^(\d{2})-(\d{2})-(\d{4})$/.exec(name);
  return d ? `${d[3]}-${d[2]}-${d[1]}` : /^\d{4}-\d{2}-\d{2}$/.test(name) ? name : '';
}

function inOrder(a: string, b: string): number {
  const [x, y] = [dayOf(a), dayOf(b)];
  return x && y ? y.localeCompare(x) : a.localeCompare(b, locale(), { numeric: true, sensitivity: 'base' });
}

/** When it was changed, in short: the hour if it was today, and if not the day. */
export function changed(at: number, now = new Date()): string {
  const d = new Date(at);
  const days = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(at).setHours(0, 0, 0, 0)) / 86400e3);
  if (days <= 0) return time(at);
  if (days === 1) return t.chat.noteList.yesterday;
  return d.toLocaleDateString(locale(), {
    day: 'numeric',
    month: 'short',
    ...(d.getFullYear() === now.getFullYear() ? {} : { year: 'numeric' }),
  });
}

/** The text with what was looked for marked. */
function marked(text: string, words: string[]): string {
  const s = fold(text);
  // Something in it takes more or less room without its accents: better whole than wrong.
  if (s.length !== text.length) return esc(text);
  const on = new Array<boolean>(text.length).fill(false);
  for (const w of words) for (let i = s.indexOf(w); i >= 0; i = s.indexOf(w, i + w.length)) on.fill(true, i, i + w.length);
  let out = '';
  for (let i = 0; i < text.length;) {
    let to = i;
    while (to < text.length && on[to] === on[i]) to++;
    out += on[i] ? `<mark>${esc(text.slice(i, to))}</mark>` : esc(text.slice(i, to));
    i = to;
  }
  return out;
}

const section = (title: string) => `<li class="sec" role="presentation">${esc(title)}</li>`;

/** A note out of its folder: with where it is and when it was changed. */
const loose = (n: NoteItem, words: string[] = [], on = false) =>
  `<li role="treeitem" aria-level="1" data-note="${esc(n.path)}" title="${esc(n.path)}" aria-selected="${on}">${SHEET}<span><b>${marked(titleOf(n.path), words)}</b><small>${marked(placeOf(n.path), words)}</small></span><time>${esc(changed(n.at))}</time></li>`;

interface Dir {
  dirs: Map<string, Dir>;
  notes: NoteItem[];
  count: number;
}
const newDir = (): Dir => ({ dirs: new Map(), notes: [], count: 0 });

function tree(notes: NoteItem[]): Dir {
  const root = newDir();
  for (const n of notes) {
    let at = root;
    for (const part of n.path.split('/').slice(0, -1)) {
      const next = at.dirs.get(part) ?? newDir();
      at.dirs.set(part, next);
      at = next;
      at.count++;
    }
    at.notes.push(n);
  }
  return root;
}

function dirHtml(dir: Dir, path: string, level: number, open: ReadonlySet<string>): string {
  const dirs = [...dir.dirs].sort((a, b) => inOrder(a[0], b[0]));
  const notes = [...dir.notes].sort((a, b) => inOrder(nameOf(a.path), nameOf(b.path)));
  const at = `role="treeitem" aria-level="${level}" style="--in:${level - 1}" aria-selected="false"`;
  return (
    dirs
      .map(([first, inside]) => {
        const own = path + first;
        let [d, whole, title] = [inside, own, readable(first)];
        // One that only has another folder goes in the same line as it; not the main ones.
        for (let only = [...d.dirs][0]; level > 1 && only && d.dirs.size === 1 && !d.notes.length; only = [...d.dirs][0]) {
          [d, whole, title] = [only[1], `${whole}/${only[0]}`, `${title} › ${readable(only[0])}`];
        }
        const isOpen = open.has(own);
        return `<li ${at} data-dir="${esc(own)}" title="${esc(whole)}" aria-expanded="${isOpen}">${CHEVRON}${FOLDER}<b>${esc(title)}</b><i>${num(d.count)}</i></li>${isOpen ? dirHtml(d, `${whole}/`, level + 1, open) : ''}`;
      })
      .join('') +
    notes
      .map((n) => `<li ${at} data-note="${esc(n.path)}" title="${esc(n.path)}">${SHEET}<b>${esc(readable(nameOf(n.path)))}</b></li>`)
      .join('')
  );
}

/** All of them, the latest changed first in `notes`: the last ones and the folders, `open` or not. */
export function listHtml(notes: NoteItem[], open: ReadonlySet<string>): string {
  if (!notes.length) return `<li class="none" role="presentation">${esc(t.chat.noteList.empty)}</li>`;
  const c = t.chat.noteList;
  // The log of the sessions changes with every message: it would always be there.
  const last = notes.filter((n) => !n.log).slice(0, RECENT);
  // With only a few, the folders already show them all.
  const recent = notes.length > RECENT && last.length ? section(c.recent) + last.map((n) => loose(n)).join('') : '';
  return `${recent}${section(c.folders)}${dirHtml(tree(notes), '', 1, open)}`;
}

/** The ones that have every word of `q` in their name or in where they are. */
export function foundHtml(notes: NoteItem[], q: string): string {
  const words = fold(q).split(/\s+/).filter(Boolean);
  const rank = (n: NoteItem) => {
    const [title, all] = [fold(titleOf(n.path)), fold(`${placeOf(n.path)} ${titleOf(n.path)} ${n.path}`)];
    if (!words.every((w) => all.includes(w))) return -1;
    // The name says more than the folder, and its beginning more than the rest.
    return words.filter((w) => title.includes(w)).length * 2 + Number(title.startsWith(words[0] ?? ''));
  };
  let hits = notes.map((n) => ({ n, score: rank(n) })).filter((h) => h.score >= 0);
  // With letters missing, the ones that look like it.
  if (!hits.length)
    hits = notes.flatMap((n) => ({ n, score: match(words.join(''), fold(titleOf(n.path)))?.score ?? -1 })).filter((h) => h.score > 0);
  if (!hits.length) return `<li class="none" role="presentation">${esc(t.chat.noNotes)}</li>`;
  hits.sort((a, b) => b.score - a.score || b.n.at - a.n.at);
  return (
    section(t.chat.noteList.found(hits.length)) +
    hits
      .slice(0, FOUND_MAX)
      .map((h, i) => loose(h.n, words, i === 0))
      .join('')
  );
}
