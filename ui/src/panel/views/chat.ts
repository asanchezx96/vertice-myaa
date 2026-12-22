// Panel: Settings › Chat. Everything the chat has to set up is here and not in its window: who
// answers, where the notes are kept and what turns recordings into text.
import {
  commands,
  errorText,
  events,
  type ChatAgent,
  type ChatAgentInfo,
  type ChatModel,
  type ChatView,
  type SpeechOption,
  type SpeechView,
} from '../../lib/api';
import { AGENT_NAMES, AGENTS, CHAT_PREFS_KEY, loadChatPrefs, saveChatPrefs, type ChatPrefs } from '../../lib/chatPrefs';
import { esc } from '../../lib/format';
import { locale, t } from '../../lib/i18n';
import { pickerHtml, type PickEvent } from '../../lib/picker';
import { optionCost, optionName } from '../../lib/speech';
import { data, toast, ui } from '../state';

let N: ChatView | null = null;
let installed: ChatAgentInfo[] = [];
const models: Partial<Record<ChatAgent, ChatModel[]>> = {};
/** What is on the page: it is repainted only when it changes, not to close an open list. */
let painted = '';

const shown = () => ui.view === 'settings' && ui.subtabs.settings === 'chat';

function whoHtml(P: ChatPrefs): string {
  const s = t.chatSettings;
  const agents = installed.length ? installed : AGENTS.map((id) => ({ id, name: AGENT_NAMES[id], installed: true }));
  const agent = pickerHtml({
    value: P.agent,
    attrs: 'data-cs="agent"',
    options: agents.map((a) => ({
      v: a.id,
      label: AGENT_NAMES[a.id],
      hint: a.installed ? undefined : t.chat.notInstalled,
      color: `var(--${a.id})`,
      disabled: !a.installed,
    })),
  });
  const own = models[P.agent] ?? [];
  const cur = P.models[P.agent];
  const known = !cur || own.some((m) => m.id === cur) ? own : [{ id: cur, name: cur }, ...own];
  const model = pickerHtml({
    value: cur,
    attrs: 'data-cs="model"',
    options: [{ v: '', label: t.chat.modelDefault }, ...known.map((m) => ({ v: m.id, label: m.name }))],
  });
  const tool = P.agent;
  const accounts = (data.F?.profiles ?? []).filter((p) => p.id === '' || (tool !== 'gemini' && p[tool]));
  const account =
    tool === 'gemini'
      ? `<span class="muted">${esc(s.oneAccount)}</span>`
      : pickerHtml({
          value: accounts.some((p) => p.id === P.account) ? P.account : '',
          attrs: 'data-cs="account"',
          options: accounts.map((p) => ({ v: p.id, label: p.name, color: p.color ?? '#777' })),
        });
  const row = (title: string, text: string, control: string) =>
    `<div class="row"><span><b>${esc(title)}</b>${text ? `<span class="muted">${esc(text)}</span>` : ''}</span><div class="cs-pick">${control}</div></div>`;
  return `<div class="panel settings"><h2 class="sh">${esc(s.who)}</h2><p class="note">${esc(s.whoText)}</p>
    ${row(s.agent, '', agent)}${row(s.model, '', model)}${row(s.account, s.accountText, account)}</div>`;
}

export function placesHtml(v: ChatView): string {
  const s = t.chatSettings;
  const cur = v.place;
  const all = cur && !v.found.some((f) => f.path === cur.path) ? [cur, ...v.found] : v.found;
  const cards = all
    .map(
      (f) =>
        `<button type="button" class="place${f.path === cur?.path ? ' on' : ''}" data-cs-place="${esc(f.path)}" title="${esc(f.path)}"><b>${esc(f.name)}${f.obsidian ? ' · Obsidian' : ''}</b><span>${esc(f.path)}</span></button>`,
    )
    .join('');
  return `<div class="panel settings"><h2 class="sh">${esc(s.notes)}</h2><p class="note">${esc(s.whereText)}</p>
    <div class="places">${cards}</div>
    <div class="bkbtns"><button type="button" class="btn small" data-cs-pick>${esc(s.pickPlace)}</button><button type="button" class="btn small" data-cs-new>${esc(s.newPlace)}</button>${cur ? `<button type="button" class="btn small ghost" data-cs-open>${esc(s.open)}</button>` : ''}</div></div>`;
}

export function speechHtml(v: SpeechView, waiting: number): string {
  const s = t.chatSettings;
  const m = v.machine;
  const card = m.gpu ? `${m.gpu} (${m.vram_gb.toLocaleString(locale())} GB)` : s.noCard;
  // What suits this computer goes first.
  const options = [...v.options].sort((a, b) => Number(b.best) - Number(a.best));
  const busy = Boolean(v.installing);
  const row = (o: SpeechOption) => {
    const inUse = o.id === v.using;
    const mark = inUse ? s.installed : o.best ? s.recommended : '';
    const button = inUse
      ? `<button type="button" class="btn small ghost" data-cs-remove${busy ? ' disabled' : ''}>${esc(s.remove)}</button>`
      : `<button type="button" class="btn small${o.best ? ' primary' : ''}" data-cs-install="${esc(o.id)}"${busy ? ' disabled' : ''}>${esc(v.using ? s.use : s.install)}</button>`;
    return `<li class="${inUse || (o.best && !v.using) ? 'on' : ''}"><div><b>${esc(optionName(o.id))}</b>${mark ? ` <span class="chip">${esc(mark)}</span>` : ''}<span class="muted">${esc(s.why[o.id] ?? '')}<br>${esc(optionCost(o))}</span></div>${button}</li>`;
  };
  const step = busy
    ? `<div class="cs-step"><span>${esc(v.installing)}</span><button type="button" class="btn small" data-cs-cancel>${esc(s.cancel)}</button></div>`
    : '';
  return `<div class="panel settings"><h2 class="sh">${esc(s.audio)}</h2><p class="note">${esc(s.audioText)}</p>
    <p class="note"><b>${esc(s.computer(m.cpu, m.threads, m.ram_gb))} · ${esc(card)}</b></p>
    ${options.length ? `<p class="note">${esc(s.chooseOne)}</p>` : `<p class="note warn">${esc(s.noOption)}</p>`}
    ${step}${v.error ? `<p class="note warn">${esc(v.error)}</p>` : ''}${busy && waiting ? `<p class="note">${esc(s.waiting(waiting))}</p>` : ''}
    <ul class="ways">${options.map(row).join('')}</ul></div>`;
}

export function render(): void {
  const root = document.querySelector('#chatSettings');
  if (!root || !shown()) return;
  const html = whoHtml(loadChatPrefs()) + (N ? placesHtml(N) + speechHtml(N.speech, N.waiting) : '');
  if (html === painted) return;
  painted = html;
  root.innerHTML = html;
}

function take(v: ChatView): void {
  if (N && v.n < N.n) return; // an older one that arrived late
  N = v;
  render();
}

async function run(call: Promise<ChatView>): Promise<void> {
  try {
    take(await call);
  } catch (e) {
    toast(t.common.error(errorText(e)));
  }
}

async function loadModels(agent: ChatAgent): Promise<void> {
  if (models[agent]) return;
  const list = await commands.chatModels(agent).catch(() => []);
  if (list.length) models[agent] = list;
  render();
}

/** Reads what there is, when the section is opened. */
export function load(): void {
  if (!shown()) return;
  painted = ''; // the language may be another
  render();
  void run(commands.chatGet());
  void loadModels(loadChatPrefs().agent);
  void commands
    .chatAgents()
    .then((list) => {
      installed = list;
      render();
    })
    .catch(() => undefined);
}

// Own listeners: they run before the panel's document-level ones and stop there.
const root = document.querySelector('#chatSettings');
root?.addEventListener('pick', (e) => {
  e.stopPropagation();
  const what = (e.target as HTMLElement).dataset.cs;
  const v = (e as PickEvent).detail.value;
  const P = loadChatPrefs();
  // An open chat follows: it hears the change of localStorage.
  if (what === 'agent') saveChatPrefs({ ...P, agent: AGENTS.find((a) => a === v) ?? P.agent });
  else if (what === 'model') saveChatPrefs({ ...P, models: { ...P.models, [P.agent]: v } });
  else if (what === 'account') saveChatPrefs({ ...P, account: v });
  painted = ''; // the picker changed by hand
  render();
  void loadModels(loadChatPrefs().agent);
});
root?.addEventListener('click', (e) => {
  const b = (e.target as Element).closest('button');
  if (!b || b.closest('.pick')) return;
  e.stopPropagation();
  const ds = b.dataset;
  if (ds.csPlace) void run(commands.notesPlace(ds.csPlace));
  else if (ds.csPick !== undefined) void run(commands.notesPickPlace());
  else if (ds.csNew !== undefined) void run(commands.notesNewPlace());
  else if (ds.csOpen !== undefined) void commands.noteOpen('').catch((x: unknown) => toast(t.common.error(errorText(x))));
  else if (ds.csInstall) void run(commands.speechInstall(ds.csInstall));
  else if (ds.csCancel !== undefined) void run(commands.speechCancel());
  else if (ds.csRemove !== undefined) void run(commands.speechRemove());
});
if (root) {
  void events.chat.listen(({ payload }) => take(payload));
  window.addEventListener('storage', (e) => {
    if (e.key === CHAT_PREFS_KEY) render();
  });
}
