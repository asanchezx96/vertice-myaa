// Chat window: one box where the user writes anything, a note or a question about any project,
// and the agent works out which it is. Here the box, who answers, what it can do without asking,
// about which company or group and the window; what is said, in conversation.ts, and the notes, in notes.ts.
import '../../styles/tokens.css';
import '../../styles/components.css';
import '../../chat.css';

import {
  commands,
  errorText,
  onFiles,
  startDrag,
  type ChatAgent,
  type ChatAgentInfo,
  type ChatModel,
  type EntryView,
  type View,
} from '../lib/api';
import { categoryIn, CATS_KEY, isFav, loadCats, loadFavs, loadProjCats, PROJ_CATS_KEY } from '../lib/categories';
import {
  AGENT_NAMES,
  AGENTS,
  areaNamed,
  areasOf,
  chatBy,
  CHAT_ABOUT_KEY,
  CHAT_PREFS_KEY,
  groupsOf,
  inProject,
  loadChatPrefs,
  mentionOf,
  MODES,
  saveChatPrefs,
  takeAbout,
  type ChatPrefs,
} from '../lib/chatPrefs';
import { esc } from '../lib/format';
import { match } from '../lib/fuzzy';
import { apply as applyTexts, locale, setLang, t } from '../lib/i18n';
import { initPickers, pickerHtml, type PickEvent, type PickOption } from '../lib/picker';
import { initConversation } from './conversation';
import { initShots, pastedImages } from './images';
import { initNotes } from './notes';
import { initVoice } from './voice';

// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element type
const $ = <T extends HTMLElement = HTMLElement>(s: string) => document.querySelector(s) as T;

const SEND = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 19V5M5 12l7-7 7 7"/></svg>';
const STOP = '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="7" y="7" width="10" height="10" rx="1.5"/></svg>';

let P: ChatPrefs = loadChatPrefs();
let F: View = { profiles: [], entries: [], plans: {} };
/** Before the backend answers, every agent is taken as installed. */
let installed: readonly ChatAgent[] = AGENTS;
const models: Partial<Record<ChatAgent, ChatModel[]>> = {};

const q = $<HTMLTextAreaElement>('#q');

/** The main folders of the notes. */
let folders: string[] = [];
const areas = () => areasOf(loadCats(), folders);

const notes = initNotes({ notice, area: () => P.area, closed: () => q.focus() });
const chat = initConversation({
  by: () => chatBy(P, F, areaNamed(P.area, areas(), loadProjCats(), F.entries)),
  note: (name) => void notes.open(name),
  areas: (list) => {
    folders = list;
    renderArea();
  },
  notice,
  shorten: (path) =>
    inProject(
      path,
      F.entries.map((e) => e.path),
    ),
  changed: () => {
    renderSend();
    void notes.refresh();
  },
});

const voice = initVoice($<HTMLButtonElement>('#mic'), {
  ready: () => chat.hears(),
  // Where the user was writing, for them to look it over before sending it.
  text: (said) => {
    const [before, after] = [q.value.slice(0, q.selectionStart), q.value.slice(q.selectionEnd)];
    const from = before && !/\s$/.test(before) ? `${before} ` : before;
    write(from + said + (after && !/^\s/.test(after) ? ` ${after}` : after), (from + said).length);
    q.focus();
  },
  notice,
});

const shots = initShots($('#shots'), { changed: () => renderSend(), notice });

function notice(text: string): void {
  $('#notice').textContent = text;
  $('#notice').hidden = !text;
}

// ---------------- who answers ----------------

/** What is on the page, not to close an open list for nothing. */
let painted = '';

function renderWho(): void {
  document.documentElement.style.setProperty('--who', `var(--${P.agent})`);
  const options = installed.flatMap((agent): PickOption[] => {
    const tool = AGENT_NAMES[agent];
    const own = models[agent] ?? [];
    const cur = P.models[agent];
    const known = !cur || own.some((m) => m.id === cur) ? own : [{ id: cur, name: cur }, ...own];
    const color = `var(--${agent})`;
    return [
      ...known.map((m) => ({ v: `${agent} ${m.id}`, label: m.name.startsWith(tool) ? m.name : `${tool} · ${m.name}`, color })),
      { v: `${agent} `, label: tool, hint: t.chat.modelDefault, color },
    ];
  });
  const html = pickerHtml({ value: `${P.agent} ${P.models[P.agent]}`, options, attrs: 'data-pick="who"' });
  if (html === painted) return;
  painted = html;
  $('#who').innerHTML = html;
}

let paintedMode = '';
const MODE_COLORS = { read: 'var(--ink-3)', ask: 'var(--info)', edits: 'var(--good)', auto: 'var(--warning)' };

function renderMode(): void {
  const options = MODES.map((m): PickOption => ({ v: m, label: t.chat.modes[m], hint: t.chat.modeHints[m], color: MODE_COLORS[m] }));
  const html = pickerHtml({ value: P.mode, options, attrs: `data-pick="mode" title="${esc(t.chat.modeHelp)}"` });
  if (html === paintedMode) return;
  paintedMode = html;
  $('#mode').innerHTML = html;
}

let paintedArea = '';

/** What it is about: only shown when there is something to choose from. */
function renderArea(): void {
  const all = areas();
  const cur = areaNamed(P.area, all, {}, [])?.name ?? '';
  const options: PickOption[] = [{ v: '', label: t.chat.all, hint: t.chat.allHint }, ...all.map((a) => ({ v: a, label: a }))];
  const html = all.length ? pickerHtml({ value: cur, options, attrs: `data-pick="area" title="${esc(t.chat.areaHelp)}"` }) : '';
  if (html === paintedArea) return;
  paintedArea = html;
  $('#area').innerHTML = html;
  $('#area').classList.toggle('some', !!cur);
}

async function loadModels(): Promise<void> {
  await Promise.all(
    installed.map(async (agent) => {
      if (models[agent]) return;
      const list = await commands.chatModels(agent).catch(() => []);
      if (list.length) models[agent] = list;
    }),
  );
  renderWho();
}

function choose(change: Partial<ChatPrefs>): void {
  P = { ...P, ...change };
  saveChatPrefs(P);
  painted = paintedArea = paintedMode = ''; // the picker changed by hand
  renderWho();
  renderMode();
  renderArea();
}

function setAgents(list: ChatAgentInfo[]): void {
  const there = list.filter((a) => a.installed).map((a) => a.id);
  const first = there[0];
  if (!first) return;
  installed = there;
  // The chosen agent is not there: the first one that is.
  if (!there.includes(P.agent)) choose({ agent: first });
  renderWho();
  void loadModels();
}

// ---------------- the box ----------------

function renderSend(): void {
  const empty = !q.value.trim() && !shots.any();
  // A message can be sent while the one before is being answered.
  const stop = chat.busy() && empty;
  const b = $<HTMLButtonElement>('#send');
  b.className = stop ? 'stop' : '';
  b.innerHTML = stop ? STOP : SEND;
  b.title = stop ? t.chat.stop : t.chat.send;
  b.setAttribute('aria-label', b.title);
  b.disabled = !stop && empty;
  $<HTMLButtonElement>('#new').disabled = chat.empty();
}

/** The box is as tall as what is written, up to its maximum. */
function grow(): void {
  q.style.height = 'auto';
  q.style.height = `${q.scrollHeight + 2}px`;
}

function write(text: string, caret = text.length): void {
  q.value = text;
  q.setSelectionRange(caret, caret);
  grow();
  renderSend();
}

async function send(): Promise<void> {
  const text = q.value.trim();
  if (!text && !shots.any()) return;
  write('');
  const images = await shots.take();
  if (!text && !images.length) return;
  if (await chat.send(text, images)) return;
  // It was not sent: nothing is lost.
  if (!q.value) write(text);
  shots.put(images);
}

/** The widget opened the chat on a project: its name goes first. */
let about = '';
function readAbout(): void {
  const name = takeAbout();
  if (!name) return;
  // It is of another company than the one chosen.
  const path = F.entries.find((e) => e.name === name)?.path;
  const group = path ? categoryIn(loadCats(), loadProjCats(), path) : '';
  if (P.area && path && group !== P.area) choose({ area: group });
  if (!q.value.trim() || q.value === about) {
    about = `${name}: `;
    write(about);
  }
  q.focus();
}

// ---------------- "@project" ----------------
let found: EntryView[] = [];
let sel = 0;

function renderMention(): void {
  const m = mentionOf(q.value, q.selectionStart);
  const box = $('#mention');
  const favs = loadFavs();
  found = m
    ? F.entries
        .filter((e) => e.exists)
        .flatMap((e) => {
          const hit = m.word ? match(m.word, e.name) : { score: 0 };
          return hit ? [{ e, score: hit.score, fav: Number(isFav(favs, e.path)) }] : [];
        })
        .sort((a, b) => b.score - a.score || b.fav - a.fav || a.e.name.localeCompare(b.e.name, locale(), { sensitivity: 'base' }))
        .map((x) => x.e)
    : [];
  sel = Math.max(0, Math.min(sel, found.length - 1));
  box.hidden = !found.length;
  box.innerHTML = found
    .map(
      (e, i) =>
        `<li role="option" data-i="${i}" class="${i === sel ? 'on' : ''}" aria-selected="${i === sel}"><b>${esc(e.name)}</b><small>${esc(e.path)}</small></li>`,
    )
    .join('');
  box.querySelector('.on')?.scrollIntoView({ block: 'nearest' });
}

function closeMention(): void {
  found = [];
  $('#mention').hidden = true;
}

function pickMention(i: number): void {
  const e = found[i];
  const m = mentionOf(q.value, q.selectionStart);
  if (!e || !m) return;
  const before = `${q.value.slice(0, m.from)}${e.name} `;
  write(before + q.value.slice(q.selectionStart).trimStart(), before.length);
  closeMention();
  q.focus();
}

// ---------------- events ----------------
q.addEventListener('input', () => {
  sel = 0;
  grow();
  renderMention();
  renderSend();
});
q.addEventListener('keydown', (e) => {
  if (e.isComposing) return;
  if (found.length) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      sel = (sel + (e.key === 'ArrowDown' ? 1 : found.length - 1)) % found.length;
      return renderMention();
    }
    if (e.key === 'Enter' || e.key === 'Tab') {
      e.preventDefault();
      return pickMention(sel);
    }
  }
  if (e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault();
    void send();
  }
});
$('#mention').addEventListener('mousedown', (e) => {
  e.preventDefault(); // the box keeps the focus
  const li = (e.target as Element).closest<HTMLElement>('li[data-i]');
  if (li) pickMention(Number(li.dataset.i));
});
$('#ask').addEventListener('submit', (e) => {
  e.preventDefault();
  if (chat.busy() && !q.value.trim() && !shots.any()) chat.stop();
  else void send();
});
// Wherever the focus is, unless something else is being written.
document.addEventListener('paste', (e) => {
  const at = e.target as Element;
  if (document.body.classList.contains('reading') || (at !== q && at.closest('input, textarea'))) return;
  const files = pastedImages(e.clipboardData);
  if (!files.length) return;
  e.preventDefault();
  shots.add(files);
  q.focus();
});
$('#new').addEventListener('click', () => {
  void chat.clear();
  q.focus();
});
const minimize = () => void commands.chatMinimize();
$('#min').addEventListener('click', minimize);
$('#close').addEventListener('click', () => void commands.chatClose());
$('#notes').addEventListener('click', () => void notes.find());
for (const bar of ['#bar', '#note header'])
  $(bar).addEventListener('mousedown', (e) => {
    if (e.button === 0 && !(e.target as Element).closest('button')) void startDrag();
  });
document.addEventListener('pick', (ev) => {
  const what = (ev.target as HTMLElement).dataset.pick;
  if (what === 'area') {
    choose({ area: (ev as PickEvent).detail.value });
    return q.focus();
  }
  if (what === 'mode') {
    choose({ mode: MODES.find((m) => m === (ev as PickEvent).detail.value) ?? P.mode });
    return q.focus();
  }
  const [agent, model = ''] = (ev as PickEvent).detail.value.split(' ');
  const a = AGENTS.find((x) => x === agent);
  if (a) choose({ agent: a, models: { ...P.models, [a]: model } });
  q.focus();
});
// A link of an answer opens in the browser, never in this window.
document.addEventListener('click', (e) => {
  const a = (e.target as Element).closest('a');
  if (!a) return;
  e.preventDefault();
  void commands.linkOpen(a.href).catch((x: unknown) => notice(errorText(x)));
});
document.addEventListener('auxclick', (e) => {
  if ((e.target as Element).closest('a')) e.preventDefault();
});
document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || e.defaultPrevented) return;
  if (notes.back() || voice.cancel() || chat.closeAgenda()) return;
  if (found.length) closeMention();
  else if (!chat.dropReply()) minimize();
});
document.addEventListener('contextmenu', (e) => {
  if (!(e.target as Element).closest('textarea, input') && !getSelection()?.toString()) e.preventDefault();
});

function applyTheme(): void {
  const th = localStorage.getItem('theme') ?? 'auto';
  if (th === 'dark' || th === 'light') document.documentElement.setAttribute('data-theme', th);
  else document.documentElement.removeAttribute('data-theme');
}
window.addEventListener('storage', (e) => {
  if (e.key === 'theme') applyTheme();
  else if (e.key === CHAT_ABOUT_KEY) readAbout();
  // Changed in Settings › Chat.
  else if (e.key === CHAT_PREFS_KEY) {
    P = loadChatPrefs();
    renderWho();
    renderMode();
    renderArea();
  } else if (e.key === CATS_KEY || e.key === PROJ_CATS_KEY) {
    renderArea();
    tellGroups();
  }
});

/** What is planned runs without any page open: the backend has to know the groups. */
const tellGroups = () => void commands.agendaGroups(groupsOf(loadCats(), loadProjCats(), F.entries)).catch(() => undefined);

async function loadFolders(): Promise<void> {
  const v = await commands.foldersGet().catch(() => null);
  if (!v) return;
  F = v;
  tellGroups();
}

initPickers();
applyTheme();
applyTexts();
renderWho();
renderMode();
renderArea();
renderSend();
q.focus();
void onFiles(
  (on) => document.body.classList.toggle('over', on),
  (paths) => void chat.listen(paths),
);
void commands
  .stateGet()
  .then((s) => {
    if (!setLang(s.lang)) return;
    painted = paintedArea = paintedMode = '';
    renderWho();
    renderMode();
    renderArea();
    renderSend();
    voice.render();
    chat.render();
  })
  .catch(() => undefined);
void commands
  .chatAgents()
  .then(setAgents)
  .catch(() => undefined);
// To know which company the project it was opened about is of.
void loadFolders().then(readAbout);
// Projects may have changed in the panel meanwhile, and the note being read in its own app.
window.addEventListener('focus', () => {
  void loadFolders();
  void notes.refresh();
});
