// Chat window: asks one of the installed agents about a project (or about anything), from the
// project's folder and with its account. The answers come from the backend (src-tauri/src/chat.rs).
import '../../styles/tokens.css';
import '../../styles/components.css';
import '../../chat.css';

import {
  commands,
  errorText,
  events,
  startDrag,
  type ChatAgent,
  type ChatAgentInfo,
  type ChatMessage,
  type ChatModel,
  type ChatStep,
  type ChatTarget,
  type ChatView,
  type EntryView,
  type View,
} from '../lib/api';
import { isFav, loadFavs } from '../lib/categories';
import { AGENTS, CHAT_PREFS_KEY, insideProject, loadChatPrefs, mentionOf, saveChatPrefs, type ChatPrefs } from '../lib/chatPrefs';
import { esc } from '../lib/format';
import { match } from '../lib/fuzzy';
import { apply as applyTexts, locale, setLang, t } from '../lib/i18n';
import { markdown } from '../lib/markdown';
import { initPickers, pickerHtml, type PickEvent, type PickOption } from '../lib/picker';

// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element type
const $ = <T extends HTMLElement = HTMLElement>(s: string) => document.querySelector(s) as T;

const SEND = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 19V5M5 12l7-7 7 7"/></svg>';
const STOP = '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="7" y="7" width="10" height="10" rx="1.5"/></svg>';
/** Before the backend answers, every agent is taken as installed. */
const NAMES: Record<ChatAgent, string> = { claude: 'Claude Code', codex: 'Codex', gemini: 'Gemini' };

let P: ChatPrefs = loadChatPrefs();
let F: View = { profiles: [], entries: [], plans: {} };
let loaded = false;
let installed: ChatAgentInfo[] = [];
const models: Partial<Record<ChatAgent, ChatModel[]>> = {};
let V: ChatView | null = null;
/** Every request takes a number: an answer that is no longer the last one asked for is dropped. */
let seq = 0;

const q = $<HTMLTextAreaElement>('#q');
const log = $('#log');

const entry = (): EntryView | undefined => F.entries.find((e) => e.path === P.project);
const usable = (e: EntryView) => e.exists && !e.missing;

/** The sign-in place `agent` really uses with this account: its own, or the normal one. */
function placeOf(id: string) {
  const own = F.profiles.find((p) => p.id === id);
  if (P.agent === 'gemini') return undefined;
  return own?.[P.agent] ? own : F.profiles.find((p) => p.id === '');
}
const accountId = () => placeOf(P.account)?.id ?? '';
const target = (): ChatTarget => ({ agent: P.agent, project: P.project, account: P.project ? '' : accountId() });

// ---------------- top bar and options ----------------

const sortedEntries = (): EntryView[] => {
  const favs = loadFavs();
  return [...F.entries].sort(
    (a, b) => Number(isFav(favs, b.path)) - Number(isFav(favs, a.path)) || a.name.localeCompare(b.name, locale(), { sensitivity: 'base' }),
  );
};

/** Repaints a picker only when it changes, so an open list is not closed for nothing. */
const painted = new Map<string, string>();
function paint(sel: string, html: string): void {
  if (painted.get(sel) === html) return;
  painted.set(sel, html);
  $(sel).innerHTML = html;
}

function renderBar(): void {
  const c = t.chat;
  const options: PickOption[] = [
    { v: '', label: c.general, hint: c.generalHint },
    ...sortedEntries().map((e) => ({ v: e.path, label: e.name, hint: e.path, color: e.color ?? '#777', disabled: !usable(e) })),
  ];
  paint('#project', pickerHtml({ value: P.project, options, attrs: 'data-pick="project"' }));
  const accounts = F.profiles.filter((p) => p.id === '' || (P.agent !== 'gemini' && p[P.agent]));
  if (P.agent === 'gemini' || !F.profiles.length) paint('#account', '');
  else if (!P.project && accounts.length > 1) {
    const list = accounts.map((p) => ({ v: p.id, label: p.name, color: p.color ?? '#777' }));
    paint('#account', pickerHtml({ value: accountId(), options: list, attrs: 'data-pick="account"' }));
  } else {
    const p = placeOf(P.project ? (entry()?.profile ?? '') : '');
    paint(
      '#account',
      p
        ? `<span class="who" title="${esc(c.account(p.name))}"><span class="dot" style="background:${p.color ?? '#777'}"></span><span>${esc(p.name)}</span></span>`
        : '',
    );
  }
  const list = installed.length ? installed : AGENTS.map((id) => ({ id, name: NAMES[id], installed: true }));
  paint(
    '#agent',
    pickerHtml({
      value: P.agent,
      attrs: 'data-pick="agent"',
      options: list.map((a) => ({
        v: a.id,
        label: NAMES[a.id],
        hint: a.installed ? undefined : c.notInstalled,
        color: `var(--${a.id})`,
        disabled: !a.installed,
      })),
    }),
  );
  const own = models[P.agent] ?? [];
  const cur = P.models[P.agent];
  const known = !cur || own.some((m) => m.id === cur) ? own : [{ id: cur, name: cur }, ...own];
  paint(
    '#model',
    pickerHtml({
      value: cur,
      attrs: `data-pick="model" title="${esc(c.model)}"`,
      options: [{ v: '', label: c.modelDefault }, ...known.map((m) => ({ v: m.id, label: m.name }))],
    }),
  );
}

// ---------------- conversation ----------------

function stepText(s: ChatStep | null | undefined): string {
  if (!s) return t.chat.thinking;
  const detail = insideProject(s.detail, P.project);
  return s.kind === 'note' ? detail : `${t.chat.steps[s.kind]} ${detail}`.trim();
}

function msgHtml(m: ChatMessage): string {
  if (m.role === 'agent') {
    const cut = m.stopped ? `<p class="stopped">${esc(t.chat.stopped)}</p>` : '';
    return `<div class="msg agent md">${markdown(m.text)}${cut}</div>`;
  }
  return `<div class="msg ${m.role}">${esc(m.text)}</div>`;
}

const liveHtml = (v: ChatView): string =>
  `${v.partial ? `<div class="msg md">${markdown(v.partial)}</div>` : ''}<div class="step"><span class="pulse"></span><span>${esc(stepText(v.step))}</span></div>`;

function blankHtml(): string {
  const c = t.chat;
  const e = entry();
  return `<div class="blank"><b>${esc(e ? c.blankProject(e.name) : c.blankGeneral)}</b><span>${F.entries.length ? c.blankHint : c.blankNoProjects}</span></div>`;
}

/** Follows the end of the conversation unless the user has scrolled up to read. */
function keepEnd(draw: () => void, force = false): void {
  const end = force || log.scrollHeight - log.scrollTop - log.clientHeight < 40;
  draw();
  if (end) log.scrollTop = log.scrollHeight;
}

function renderSend(): void {
  const busy = V?.busy ?? false;
  const b = $<HTMLButtonElement>('#send');
  b.className = busy ? 'stop' : '';
  b.innerHTML = busy ? STOP : SEND;
  b.title = busy ? t.chat.stop : t.chat.send;
  b.setAttribute('aria-label', b.title);
  b.disabled = !busy && !q.value.trim();
  $<HTMLButtonElement>('#new').disabled = busy || !V?.messages.length;
}

function render(toEnd = false): void {
  document.documentElement.style.setProperty('--who', `var(--${P.agent})`);
  renderBar();
  const v = V;
  keepEnd(() => {
    if (!v) log.innerHTML = '';
    else if (!v.messages.length && !v.busy) log.innerHTML = blankHtml();
    else log.innerHTML = v.messages.map(msgHtml).join('') + (v.busy ? `<div id="live">${liveHtml(v)}</div>` : '');
  }, toEnd);
  renderSend();
}

function notice(text: string): void {
  $('#notice').textContent = text;
  $('#notice').hidden = !text;
}

/** Runs a request that gives back the conversation, unless another one was made meanwhile. */
async function show(call: Promise<ChatView>, toEnd = true): Promise<boolean> {
  const mine = ++seq;
  try {
    const v = await call;
    if (mine === seq) {
      V = v;
      render(toEnd);
    }
    return true;
  } catch (e) {
    if (mine === seq) {
      notice(errorText(e));
      render();
    }
    return false;
  }
}

const reload = (toEnd = true) => show(commands.chatGet(target()), toEnd);

async function loadModels(agent: ChatAgent): Promise<void> {
  if (models[agent]) return;
  const list = await commands.chatModels(agent).catch(() => []);
  if (list.length) models[agent] = list;
  renderBar();
}

/** Another project, account, agent or model. */
function choose(change: Partial<ChatPrefs>): void {
  const before = JSON.stringify(target());
  P = { ...P, ...change };
  saveChatPrefs(P);
  notice('');
  void loadModels(P.agent);
  if (JSON.stringify(target()) === before) return renderBar();
  V = null;
  render();
  void reload();
}

async function send(): Promise<void> {
  const text = q.value.trim();
  if (!text || V?.busy) return;
  notice('');
  q.value = '';
  grow();
  if (!(await show(commands.chatSend(target(), P.models[P.agent], text))) && !q.value) {
    q.value = text; // it was not sent: nothing typed is lost
    grow();
    renderSend();
  }
}

// ---------------- "@project" ----------------
let found: EntryView[] = [];
let sel = 0;

function renderMention(): void {
  const m = mentionOf(q.value);
  const box = $('#mention');
  found =
    m === null
      ? []
      : sortedEntries()
          .filter(usable)
          .flatMap((e) => {
            const hit = m ? match(m, e.name) : { score: 0 };
            return hit ? [{ e, score: hit.score }] : [];
          })
          .sort((a, b) => b.score - a.score)
          .map((x) => x.e);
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

function pickMention(i: number): void {
  const e = found[i];
  if (!e) return;
  q.value = '';
  grow();
  renderMention();
  choose({ project: e.path });
  q.focus();
}

/** The box is as tall as what is written, up to its maximum. */
function grow(): void {
  q.style.height = 'auto';
  q.style.height = `${q.scrollHeight + 2}px`;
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
  e.preventDefault(); // the question keeps the focus
  const li = (e.target as Element).closest<HTMLElement>('li[data-i]');
  if (li) pickMention(Number(li.dataset.i));
});
$('#ask').addEventListener('submit', (e) => {
  e.preventDefault();
  if (V?.busy) void commands.chatStop(target()).catch((x: unknown) => notice(errorText(x)));
  else void send();
});
$('#new').addEventListener('click', () => {
  notice('');
  void show(commands.chatClear(target()));
  q.focus();
});
$('#term').addEventListener('click', () => {
  notice('');
  void commands.chatTerminal(target()).catch((x: unknown) => notice(errorText(x)));
});
$('#close').addEventListener('click', () => void commands.chatClose());
$('#bar').addEventListener('mousedown', (e) => {
  if (e.button === 0 && !(e.target as Element).closest('button, .pick')) void startDrag();
});
document.addEventListener('pick', (ev) => {
  const what = (ev.target as HTMLElement).dataset.pick;
  const v = (ev as PickEvent).detail.value;
  if (what === 'project') choose({ project: v });
  else if (what === 'account') choose({ account: v });
  else if (what === 'agent') choose({ agent: AGENTS.find((a) => a === v) ?? 'claude' });
  else if (what === 'model') choose({ models: { ...P.models, [P.agent]: v } });
  // The picker was changed by hand: the next paint must not take it as already painted.
  painted.clear();
  renderBar();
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
  if (found.length) {
    q.value = '';
    renderMention();
    renderSend();
  } else void commands.chatClose();
});
document.addEventListener('contextmenu', (e) => {
  if (!(e.target as Element).closest('textarea') && !getSelection()?.toString()) e.preventDefault();
});

function applyTheme(): void {
  const th = localStorage.getItem('theme') ?? 'auto';
  if (th === 'dark' || th === 'light') document.documentElement.setAttribute('data-theme', th);
  else document.documentElement.removeAttribute('data-theme');
}
window.addEventListener('storage', (e) => {
  if (e.key === 'theme') applyTheme();
  // The widget asked for another project.
  else if (e.key === CHAT_PREFS_KEY) choose(loadChatPrefs());
});

async function loadFolders(): Promise<void> {
  F = await commands.foldersGet().catch(() => F);
  const first = !loaded;
  loaded = true;
  // The project was removed from the list.
  if (P.project && F.entries.length && !entry()) choose({ project: '' });
  else if (first) void reload();
  else renderBar();
}

initPickers();
applyTheme();
applyTexts();
renderSend();
q.focus();
void events.chat.listen(({ payload: e }) => {
  if (e.key !== V?.key) return;
  if (!e.busy) return void reload(false);
  V = { ...V, busy: true, partial: e.partial, step: e.step };
  const live = document.querySelector('#live');
  const v = V;
  if (live) keepEnd(() => (live.innerHTML = liveHtml(v)));
  else render();
});
void commands
  .stateGet()
  .then((s) => setLang(s.lang) && render())
  .catch(() => undefined);
void commands
  .chatAgents()
  .then((list) => {
    installed = list;
    // The chosen agent is not there: the first one that is.
    const first = list.find((a) => a.installed);
    if (first && !list.some((a) => a.id === P.agent && a.installed)) choose({ agent: first.id });
    else renderBar();
  })
  .catch(() => undefined);
void loadModels(P.agent);
void loadFolders();
// Projects may have changed in the panel meanwhile.
window.addEventListener('focus', () => void loadFolders());
