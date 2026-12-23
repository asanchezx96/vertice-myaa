// The user's notes inside the chat window: find one, read it, tick its tasks and change it,
// without opening the app they are kept with. It covers the conversation while it is open. The
// backend writes the file, and only if it is still as it was read here (src-tauri/src/chat.rs).
import { commands, errorText, type NoteText } from '../lib/api';
import { esc } from '../lib/format';
import { match } from '../lib/fuzzy';
import { t } from '../lib/i18n';
import { itemText, markdown } from '../lib/markdown';

export interface NotesHost {
  notice: (text: string) => void;
  /** It has been closed: the conversation is there again. */
  closed: () => void;
}

/** As many as anyone looks through. */
const FOUND_MAX = 60;
const COVERED = ['bar', 'pin', 'split', 'log', 'mention', 'ask'];

const name = (path: string) => (path.split('/').at(-1) ?? path).replace(/\.(md|markdown|txt)$/i, '');
/** To find "café" by "cafe". */
const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '');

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

export function findHtml(paths: string[], q: string): string {
  const word = fold(q).toLowerCase().replace(/\s+/g, '');
  const hits = paths
    .flatMap((path, i) => {
      // The name says more than the folder.
      const own = match(word, fold(name(path)));
      const hit = own ? own.score + 5 : match(word, fold(path))?.score;
      return hit === undefined ? [] : [{ path, score: word ? hit : -i }];
    })
    .sort((a, b) => b.score - a.score)
    .slice(0, FOUND_MAX);
  if (!hits.length) return `<li class="none">${esc(t.chat.noNotes)}</li>`;
  return hits
    .map(({ path }, i) => {
      const dir = path.split('/').slice(0, -1).join(' › ');
      return `<li role="option" data-note="${esc(path)}" aria-selected="${i === 0}"><b>${esc(name(path))}</b><small>${esc(dir)}</small></li>`;
    })
    .join('');
}

export function initNotes(host: NotesHost) {
  const box = document.getElementById('note') as HTMLElement;
  // eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element type
  const $ = <T extends HTMLElement = HTMLElement>(s: string) => box.querySelector(s) as T;
  const view = $('article');
  const area = $<HTMLTextAreaElement>('textarea');
  const q = $<HTMLInputElement>('.find input');

  let mode: '' | 'find' | 'read' | 'edit' = '';
  let note: NoteText = { path: '', text: '' };
  /** The ones gone through to get here, by their links. */
  let before: string[] = [];
  let paths: string[] = [];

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
    title.textContent = m === 'find' ? '' : name(note.path);
    title.title = note.path;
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

  async function open(which: string, back = false): Promise<void> {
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

  async function find(): Promise<void> {
    host.notice('');
    try {
      paths = await commands.noteList();
    } catch (e) {
      return fail(e);
    }
    before = [];
    q.value = '';
    $('.find ul').innerHTML = findHtml(paths, '');
    show('find');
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
    else if (mode === 'read' && before.length) void open(before.pop() ?? '', true);
    else show('');
    return true;
  }

  box.addEventListener('click', (e) => {
    const at = e.target as Element;
    const to = at.closest<HTMLElement>('[data-note]')?.dataset.note;
    const what = at.closest<HTMLElement>('[data-do]')?.dataset.do;
    if (to) void open(to);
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
  q.addEventListener('input', () => ($('.find ul').innerHTML = findHtml(paths, q.value)));
  q.addEventListener('keydown', (e) => {
    const all = [...box.querySelectorAll<HTMLElement>('.find [data-note]')];
    const i = all.findIndex((l) => l.ariaSelected === 'true');
    if (e.key === 'Enter' && !e.isComposing) {
      const to = all[i]?.dataset.note;
      if (to) void open(to);
    } else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && all.length) {
      e.preventDefault();
      const next = all[(i + (e.key === 'ArrowDown' ? 1 : all.length - 1)) % all.length];
      all.forEach((l) => l.setAttribute('aria-selected', String(l === next)));
      next?.scrollIntoView({ block: 'nearest' });
    }
  });

  return {
    open: (which: string) => open(which),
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
