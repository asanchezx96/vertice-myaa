// The user's notes inside the chat window: find one, read it, tick its tasks and change it,
// without opening the app they are kept with. It covers the conversation while it is open. The
// backend writes the file, and only if it is still as it was read here (src-tauri/src/chat.rs).
import { commands, errorText, type NoteItem, type NoteText } from '../lib/api';
import { esc } from '../lib/format';
import { t } from '../lib/i18n';
import { itemText, markdown } from '../lib/markdown';
import { foundHtml, listHtml, nameOf } from './noteList';

export interface NotesHost {
  /** The company or folder the chat is about, '' for everything: its notes are at hand. */
  area: () => string;
  notice: (text: string) => void;
  /** It has been closed: the conversation is there again. */
  closed: () => void;
}

const COVERED = ['bar', 'pin', 'split', 'log', 'mention', 'ask'];
/** The folders left open in the list. */
const OPEN_KEY = 'vertice:notes-open';

function openDirs(): Set<string> {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(OPEN_KEY) ?? '[]');
    return new Set(Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []);
  } catch {
    return new Set();
  }
}

/** A note as it is read. Its properties are left out; its tasks can be ticked. */
export function noteHtml(text: string): string {
  // Empty lines in their place: each task keeps its line.
  const body = text.replace(/^---\n[\s\S]*?\n---(?=\n|$)/, (props) => props.replace(/[^\n]/g, ''));
  return (
    markdown(body, { levels: true, item: (line, was) => itemText(was, `data-line="${line}"`) }) ||
    `<p class="none">${esc(t.chat.emptyNote)}</p>`
  );
}

/** The text with the task of a line ticked, or not any more. */
export function tick(text: string, line: number): string {
  const lines = text.split('\n');
  lines[line] = (lines[line] ?? '').replace(
    /^(\s*(?:[-*+]|\d+[.)])\s+\[)([ xX])\]/,
    (_, head: string, was: string) => `${head}${was === ' ' ? 'x' : ' '}]`,
  );
  return lines.join('\n');
}

export function initNotes(host: NotesHost) {
  const box = document.getElementById('note') as HTMLElement;
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element type
  const $ = <T extends HTMLElement = HTMLElement>(s: string) => box.querySelector(s) as T;
  const view = $('article');
  const area = $<HTMLTextAreaElement>('textarea');
  const q = $<HTMLInputElement>('.find input');
  const list = $('.find ul');

  let mode: '' | 'find' | 'read' | 'edit' = '';
  let note: NoteText = { path: '', text: '' };
  /** The ones gone through to get here, by their links. */
  let before: string[] = [];
  let all: NoteItem[] = [];
  let open = openDirs();

  const dirty = () => mode === 'edit' && area.value !== note.text;

  function show(m: typeof mode): void {
    mode = m;
    box.hidden = !m;
    document.body.classList.toggle('reading', !!m);
    // What is behind cannot be reached with the keyboard either.
    for (const id of COVERED) document.getElementById(id)?.toggleAttribute('inert', !!m);
    view.hidden = m !== 'read';
    area.hidden = m !== 'edit';
    $('.find').hidden = m !== 'find';
    $('[data-do="edit"]').hidden = m !== 'read';
    $('[data-do="out"]').hidden = m !== 'read';
    $('[data-do="save"]').hidden = $('[data-do="discard"]').hidden = m !== 'edit';
    const title = $('header b');
    title.textContent = m === 'find' ? t.chat.noteList.title : nameOf(note.path);
    title.title = m === 'find' ? '' : note.path;
    if (!m) host.closed();
  }

  function read(n: NoteText, keep = false): void {
    const at = keep ? view.scrollTop : 0;
    note = n;
    view.innerHTML = noteHtml(n.text);
    show('read');
    view.scrollTop = at;
    if (!keep) view.focus();
  }

  const fail = (e: unknown) => host.notice(errorText(e));

  async function openNote(which: string, back = false): Promise<void> {
    host.notice('');
    try {
      const n = await commands.noteRead(which);
      if (dirty()) return host.notice(t.chat.unsaved);
      if (!back) before = mode === 'read' && n.path !== note.path ? [...before, note.path] : mode ? before : [];
      read(n);
    } catch (e) {
      fail(e);
    }
  }

  const paint = () => (list.innerHTML = q.value.trim() ? foundHtml(all, q.value) : listHtml(all, open));
  const rows = () => [...list.querySelectorAll<HTMLElement>('[data-note], [data-dir]')];

  /** Only one is marked, be it with the keyboard or with the mouse. */
  function choose(row: HTMLElement | undefined): void {
    for (const l of rows()) l.setAttribute('aria-selected', String(l === row));
  }

  /** Opens or closes a folder of the list. */
  function toggle(dir: string): void {
    if (!open.delete(dir)) open.add(dir);
    localStorage.setItem(OPEN_KEY, JSON.stringify([...open]));
    paint();
    choose(rows().find((l) => l.dataset.dir === dir));
  }

  async function find(): Promise<void> {
    host.notice('');
    try {
      all = await commands.noteList();
    } catch (e) {
      return fail(e);
    }
    before = [];
    q.value = '';
    open = openDirs();
    const area = host.area();
    const own = all.map((n) => n.path.split('/')[0] ?? '').find((d) => d.localeCompare(area, undefined, { sensitivity: 'base' }) === 0);
    if (own) open.add(own);
    paint();
    show('find');
    list.scrollTop = 0;
    q.focus();
  }

  async function save(text: string): Promise<void> {
    host.notice('');
    try {
      read(await commands.noteSave(note.path, text, note.text), true);
    } catch (e) {
      fail(e);
      // A box that was ticked goes back to what the note says.
      if (mode === 'read') view.innerHTML = noteHtml(note.text);
    }
  }

  function edit(): void {
    // At the same height it was being read.
    const at = view.scrollTop / Math.max(1, view.scrollHeight - view.clientHeight);
    area.value = note.text;
    show('edit');
    area.focus();
    area.setSelectionRange(0, 0);
    area.scrollTop = at * (area.scrollHeight - area.clientHeight);
  }

  /** One step back: from changing it, to the note before or to the conversation. `false` if it was closed. */
  function back(): boolean {
    if (!mode) return false;
    host.notice('');
    if (dirty()) host.notice(t.chat.unsaved);
    else if (mode === 'edit') read(note, true);
    else if (mode === 'read' && before.length) void openNote(before.pop() ?? '', true);
    else show('');
    return true;
  }

  box.addEventListener('click', (e) => {
    const at = e.target as Element;
    const to = at.closest<HTMLElement>('[data-note]')?.dataset.note;
    const what = at.closest<HTMLElement>('[data-do]')?.dataset.do;
    const dir = at.closest<HTMLElement>('[data-dir]')?.dataset.dir;
    if (to) void openNote(to);
    else if (dir) toggle(dir);
    else if (what === 'back') back();
    else if (what === 'edit') edit();
    else if (what === 'save') void save(area.value);
    else if (what === 'discard') read(note, true);
    else if (what === 'out') void commands.noteOpen(note.path).catch(fail);
  });
  view.addEventListener('change', (e) => {
    const line = (e.target as HTMLElement).dataset.line;
    if (line !== undefined) void save(tick(note.text, Number(line)));
  });
  box.addEventListener('keydown', (e) => {
    if (e.key.toLowerCase() === 's' && e.ctrlKey && !e.altKey) {
      e.preventDefault();
      if (mode === 'edit') void save(area.value);
    }
  });
  q.addEventListener('input', () => {
    paint();
    list.scrollTop = 0;
  });
  list.addEventListener('mousemove', (e) => {
    const row = (e.target as Element).closest<HTMLElement>('[data-note], [data-dir]');
    if (row && row.ariaSelected !== 'true') choose(row);
  });
  list.addEventListener('mouseleave', () => {
    // What was found keeps the one Enter opens.
    choose(q.value.trim() ? rows()[0] : undefined);
  });
  // The keyboard stays in the box.
  list.addEventListener('mousedown', (e) => e.preventDefault());
  q.addEventListener('keydown', (e) => {
    const shown = rows();
    const i = shown.findIndex((l) => l.ariaSelected === 'true');
    const { note: to, dir } = shown[i]?.dataset ?? {};
    if (e.key === 'Enter' && !e.isComposing) {
      if (to) void openNote(to);
      else if (dir) toggle(dir);
    } else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && shown.length) {
      e.preventDefault();
      const next = e.key === 'ArrowDown' ? shown[(i + 1) % shown.length] : shown.at(i > 0 ? i - 1 : -1);
      choose(next);
      next?.scrollIntoView({ block: 'nearest' });
    } else if (dir && !q.value && e.key === (open.has(dir) ? 'ArrowLeft' : 'ArrowRight')) {
      e.preventDefault();
      toggle(dir);
    }
  });

  return {
    open: (which: string) => openNote(which),
    find,
    back,
    /** The note may have been changed by an answer or by another app. */
    async refresh(): Promise<void> {
      const reading = () => mode === 'read';
      if (!reading()) return;
      const n = await commands.noteRead(note.path).catch(() => null);
      if (n && reading() && n.path === note.path && n.text !== note.text) read(n, true);
    },
  };
}
