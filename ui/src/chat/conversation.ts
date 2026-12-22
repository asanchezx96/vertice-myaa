// The conversation of the chat window. The user writes whatever comes up or drops a recording;
// the agent answers and says where each note goes, and the backend files it
// (src-tauri/src/chat.rs). What is not clear is asked when the user finishes. Here only the
// answers being written live; the rest is the backend's. Where the notes are kept and what
// transcribes the recordings is set in the panel, not here.
import {
  commands,
  errorText,
  events,
  type ChatAnswer,
  type ChatBy,
  type ChatDoubt,
  type ChatMessage,
  type ChatStep,
  type ChatView,
  type NoteChange,
} from '../lib/api';
import { esc } from '../lib/format';
import { t } from '../lib/i18n';
import { markdown } from '../lib/markdown';
import { optionCost, optionName } from '../lib/speech';

export interface ChatHost {
  /** Who answers: agent, account and model. */
  by: () => ChatBy;
  notice: (text: string) => void;
  /** A path as it is shown. */
  shorten: (path: string) => string;
  /** Something the box or its buttons depend on changed. */
  changed: () => void;
}

// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element type
const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
/** A note by its name; "README" says nothing without its folder. */
const stem = (file: string) => {
  const parts = file.replace(/\.(md|markdown|txt)$/i, '').split('/');
  return parts.slice(/^(readme|index)$/i.test(parts.at(-1) ?? '') ? -2 : -1).join('/');
};
/** Without the mark of its list or task: here each one has its own. */
const bare = (text: string) => text.replace(/^\s*[-*+]\s+(\[.\]\s+)?/, '');
const noteBtn = (file: string) =>
  `<button type="button" class="note" data-note="${esc(file)}" title="${esc(file)}">${esc(stem(file))}</button>`;

function changeHtml(c: NoteChange): string {
  const n = t.chat;
  const check = c.project
    ? ` · <button type="button" class="linkbtn" data-check="${esc(c.project)}" data-text="${esc(bare(c.text))}" title="${esc(n.inCodeHelp(c.project))}">${esc(n.inCode)}</button>`
    : '';
  const text = c.kind === 'moved' ? `<p>${esc(n.movedFrom(c.text))}</p>` : markdown(bare(c.text));
  const done = c.kind === 'edited' && /^\s*[-*+]\s+\[x\]/i.test(c.text);
  return `<li class="${c.kind}"><div class="md">${text}</div><small>${esc(done ? n.markedDone : n.change[c.kind])} ${noteBtn(c.file)}${check}</small></li>`;
}

export function messageHtml(m: ChatMessage): string {
  const n = t.chat;
  if (m.role === 'user') return `<div class="msg user">${esc(m.text)}</div>`;
  if (m.role === 'error') {
    const buttons = [
      m.settings ? `<button type="button" class="btn small" data-settings>${esc(n.settings)}</button>` : '',
      m.can_retry ? `<button type="button" class="btn small" data-retry="${m.id}">${esc(n.retry)}</button>` : '',
    ].join('');
    return `<div class="msg error">${esc(m.text)}${buttons ? `<div class="row">${buttons}</div>` : ''}</div>`;
  }
  const rows = [
    ...m.changes.map(changeHtml),
    ...m.known.map(
      (k) =>
        `<li class="known"><div class="md">${markdown(bare(k.text))}</div><small>${esc(k.done ? n.knownDone : n.known)} ${noteBtn(k.file)}</small></li>`,
    ),
  ].join('');
  const foot = [
    m.stopped ? `<span>${esc(n.stopped)}</span>` : '',
    m.doubts ? `<span>${esc(n.later(m.doubts))}</span>` : '',
    m.can_undo ? `<button type="button" class="linkbtn" data-undo="${m.id}">${esc(n.undo)}</button>` : '',
    m.undone ? `<span>${esc(n.undone)}</span>` : '',
  ].join('');
  return `<div class="msg agent${m.undone ? ' undone' : ''}">${m.text ? `<div class="md">${markdown(m.text)}</div>` : ''}${rows ? `<ul class="filed">${rows}</ul>` : ''}${foot ? `<div class="foot">${foot}</div>` : ''}</div>`;
}

export function questionsHtml(doubts: ChatDoubt[], drafts: ReadonlyMap<number, string>): string {
  const n = t.chat;
  const one = (d: ChatDoubt) => {
    const draft = drafts.get(d.id) ?? '';
    const options = d.options
      .map((o) => `<button type="button" class="opt" data-opt="${esc(o)}" aria-pressed="${o === draft}">${esc(o)}</button>`)
      .join('');
    // What was typed is shown in the box; a chosen option, in its button.
    const typed = d.options.includes(draft) ? '' : draft;
    return `<fieldset data-q="${d.id}">${d.note ? `<blockquote>${esc(d.note)}</blockquote>` : ''}<legend>${esc(d.question)}</legend>
      ${options ? `<div class="options">${options}</div>` : ''}
      <input type="text" maxlength="2000" spellcheck="false" placeholder="${esc(n.other)}" aria-label="${esc(d.question)}" value="${esc(typed)}" />
      <button type="button" class="linkbtn" data-drop="${d.id}">${esc(n.drop)}</button></fieldset>`;
  };
  return `<form class="questions"><b>${esc(n.questionsTitle(doubts.length))}</b>${doubts.map(one).join('')}
    <div class="row"><button type="submit" class="btn small primary">${esc(n.save)}</button><button type="button" class="btn small ghost" data-leave>${esc(n.leave)}</button></div></form>`;
}

function stepText(s: ChatStep | null | undefined, shorten: (path: string) => string): string {
  const c = t.chat;
  if (!s) return c.thinking;
  const detail = shorten(s.detail);
  return s.kind === 'note' ? detail : `${c.steps[s.kind]} ${detail}`.trim();
}

function blankHtml(v: ChatView): string {
  const c = t.chat;
  const place = v.place
    ? ''
    : `<span>${esc(c.noPlace)}</span><button type="button" class="btn small" data-settings>${esc(c.settings)}</button>`;
  return `<div class="blank"><b>${esc(c.blank)}</b><span>${esc(c.blankText)}</span><span>${esc(c.blankNotes)}</span>${place}</div>`;
}

/** Recordings that wait for something to transcribe them: what suits this computer, and where to install it. */
export function setupHtml(v: ChatView): string {
  const n = t.chat;
  const s = v.speech;
  const waiting = v.waiting
    ? `<p>${esc(t.chatSettings.waiting(v.waiting))} <button type="button" class="linkbtn" data-forget>${esc(t.chatSettings.forget)}</button></p>`
    : '';
  if (s.installing)
    return `<div class="setup"><div class="step"><span class="pulse"></span><span>${esc(s.installing)}</span></div>${waiting}</div>`;
  const best = s.options.find((o) => o.best);
  return `<div class="setup"><b>${esc(n.needSpeech)}</b><p>${esc(best ? n.suits(optionName(best.id), optionCost(best)) : t.chatSettings.noOption)}</p>${s.error ? `<p class="bad">${esc(s.error)}</p>` : ''}${waiting}
    <button type="button" class="btn small primary" data-settings>${esc(n.settings)}</button></div>`;
}

export function initConversation(host: ChatHost) {
  const list = el('log');
  let V: ChatView | null = null;
  /** Answers being written. */
  const drafts = new Map<number, string>();
  /** The user wants to file a recording and there is nothing to transcribe it with. */
  let setup = false;
  /** What is on the page: it is repainted only when it changes, not to lose what is being used. */
  let painted = '';

  const asking = (): ChatDoubt[] => (V?.ending && !V.busy ? V.doubts.filter((d) => !d.left) : []);

  function renderLive(): void {
    const live = el('live');
    if (!V?.busy) return;
    const more = V.queued ? ` · ${t.chat.queued(V.queued)}` : '';
    live.innerHTML = `${V.partial ? `<div class="msg md">${markdown(V.partial)}</div>` : ''}<div class="step"><span class="pulse"></span><span>${esc(stepText(V.step, host.shorten) + more)}</span></div>`;
  }

  /** Follows the end of the conversation unless the user has scrolled up to read. */
  function keepEnd(draw: () => void, force = false): void {
    const end = force || list.scrollHeight - list.scrollTop - list.clientHeight < 40;
    draw();
    if (end) list.scrollTop = list.scrollHeight;
  }

  function render(toEnd = false): void {
    if (!V) return;
    const v = V;
    const n = t.chat;
    const end = el<HTMLButtonElement>('end');
    end.hidden = !(v.open || v.doubts.length);
    end.disabled = v.ending;
    end.textContent = v.ending && v.busy ? n.finishing : v.doubts.length ? `${n.finish} · ${n.questions(v.doubts.length)}` : n.finish;

    const ask = asking();
    const need = !v.speech.using && (setup || v.waiting > 0) ? setupHtml(v) : '';
    const html =
      v.messages.length || ask.length || v.busy || need
        ? `${v.messages.map(messageHtml).join('')}<div id="live"${v.busy ? '' : ' hidden'}></div>${need}${ask.length ? questionsHtml(ask, drafts) : ''}`
        : blankHtml(v);
    keepEnd(() => {
      if (painted !== html) {
        painted = html;
        list.innerHTML = html;
      }
      if (v.busy) renderLive();
    }, toEnd);
    // The questions are read from the first one.
    if (toEnd && ask.length) list.querySelector('.questions')?.scrollIntoView({ block: 'start' });
    host.changed();
  }

  function take(v: ChatView, toEnd = false): void {
    if (V && v.n < V.n) return; // an older one that arrived late
    const added = v.messages.at(-1)?.id !== V?.messages.at(-1)?.id;
    const asked = asking().length;
    V = v;
    if (v.speech.using) setup = false;
    for (const id of drafts.keys()) if (!v.doubts.some((d) => d.id === id)) drafts.delete(id);
    render(toEnd || added || asking().length > asked);
  }

  async function run(call: Promise<ChatView>, toEnd = false): Promise<boolean> {
    host.notice('');
    try {
      take(await call, toEnd);
      return true;
    } catch (e) {
      host.notice(errorText(e));
      return false;
    }
  }

  const fail = (e: unknown) => host.notice(errorText(e));
  const settings = () => void commands.chatSettings().catch(fail);
  /** With nothing to transcribe them, they wait while the user installs it. */
  const listen = (paths: string[]) => run(commands.chatAudio(host.by(), paths), true);
  const send = (text: string) => run(commands.chatSend(host.by(), text), true);

  list.addEventListener('click', (e) => {
    const b = (e.target as Element).closest('button');
    if (!b) return;
    const ds = b.dataset;
    const doubt = Number(b.closest<HTMLElement>('[data-q]')?.dataset.q);
    if (ds.settings !== undefined) settings();
    else if (ds.forget !== undefined) {
      setup = false;
      void run(commands.chatDropWaiting());
    } else if (ds.note) void commands.noteOpen(ds.note).catch(fail);
    else if (ds.undo) void run(commands.chatUndo(Number(ds.undo)));
    else if (ds.retry) void run(commands.chatRetry(host.by(), Number(ds.retry)));
    else if (ds.check) void send(t.chat.inCodeAsk(ds.check, ds.text ?? ''));
    else if (ds.drop) void run(commands.chatAnswer(host.by(), [{ id: Number(ds.drop), text: '' }], false));
    else if (ds.leave !== undefined) {
      drafts.clear();
      void run(commands.chatAnswer(host.by(), [], true), true);
    } else if (ds.opt !== undefined) {
      if (drafts.get(doubt) === ds.opt) drafts.delete(doubt);
      else drafts.set(doubt, ds.opt);
      render();
    }
  });
  list.addEventListener('input', (e) => {
    const box = e.target as HTMLInputElement;
    const field = box.closest<HTMLElement>('[data-q]');
    if (!field) return;
    drafts.set(Number(field.dataset.q), box.value);
    // Written instead of chosen. Without repainting, not to lose the box being used.
    for (const o of field.querySelectorAll('.opt')) o.setAttribute('aria-pressed', 'false');
    painted = '';
  });
  list.addEventListener('submit', (e) => {
    e.preventDefault();
    const answers: ChatAnswer[] = asking().flatMap((d) => {
      const text = drafts.get(d.id)?.trim();
      return text ? [{ id: d.id, text }] : [];
    });
    // What was not answered stays for another time.
    void run(commands.chatAnswer(host.by(), answers, true), true);
  });

  el('rec').addEventListener('click', () => {
    if (!V?.place) return settings();
    if (!V.speech.using) {
      setup = true;
      return render(true);
    }
    void commands
      .chatPickAudio()
      .then((paths) => (paths.length ? listen(paths) : false))
      .catch(fail);
  });
  el('end').addEventListener('click', () => void run(commands.chatFinish(), true));
  void events.chat.listen(({ payload }) => take(payload));
  void events.chatLive.listen(({ payload: { partial, step } }) => {
    if (!V?.busy) return;
    V = { ...V, partial, step };
    keepEnd(renderLive);
  });
  void run(commands.chatGet(), true);

  return {
    /** The language changed. */
    render(): void {
      painted = '';
      render();
    },
    busy: (): boolean => V?.busy ?? false,
    empty: (): boolean => !V?.messages.length || V.busy,
    clear: () => run(commands.chatClear(), true),
    stop: () => void commands.chatStop().catch(fail),
    /** Sends what was written; `false` if it could not be sent. */
    send,
    listen,
  };
}
