// The conversation of the chat window. The user writes whatever comes up or drops a recording;
// the agent answers and says where each note goes, and the backend files it
// (src-tauri/src/chat.rs). What is not clear is asked when the user finishes. Here only the
// answers being written live; the rest is the backend's. Where the notes are kept and what
// transcribes the recordings is set in the panel, not here.
//
// What the agent wants to do and has to be allowed is shown at the end, in words; the command or
// the change as it is, on the other side of the same card.
//
// The answer being gone through stays above, with its own scroll: a click on its lines chooses the
// ones the next message replies to, and they change there.
import {
  commands,
  errorText,
  events,
  type ChatAnswer,
  type ChatBy,
  type ChatDoubt,
  type ChatLine,
  type ChatMessage,
  type ChatPermit,
  type ChatStep,
  type ChatView,
  type NoteChange,
  type PermitAnswer,
} from '../lib/api';
import { AGENT_NAMES } from '../lib/chatPrefs';
import { esc } from '../lib/format';
import { t } from '../lib/i18n';
import { itemText, markdown } from '../lib/markdown';
import { optionCost, optionName } from '../lib/speech';
import { agendaHtml, dueHtml, plannedHtml } from './agenda';
import { fillImages, imagesHtml } from './images';
import { initSplit } from './split';

export interface ChatHost {
  /** Who answers: agent, account and model. */
  by: () => ChatBy;
  notice: (text: string) => void;
  /** A path as it is shown. */
  shorten: (path: string) => string;
  /** Something the box or its buttons depend on changed. */
  changed: () => void;
  /** Opens a note in this window. */
  note: (name: string) => void;
  /** The main folders of the notes. */
  areas: (folders: string[]) => void;
}

const REPLY = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 14 4 9l5-5M4 9h10a6 6 0 0 1 6 6v4"/></svg>';
const FOLD = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';
const PIN = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 4h6l-1 6 4 4H6l4-4zM12 14v6"/></svg>';
/** A click this soon after something is asked was meant for what was there before. */
const TOO_SOON = 400;
/** An answer shorter than this is not worth keeping in view. */
const SHORT = 200;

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

/** How a line of an answer reads now, and what became of it. */
function lineNow(m: ChatMessage, line: number, was: string) {
  const marks = (m.marks ?? []).filter((k) => k.line === line);
  return { state: marks.at(-1)?.state, text: marks.filter((k) => k.text).at(-1)?.text ?? was };
}

/** An answer as it is now. Its lines can be replied to; the ones in `waiting` have a reply on its way. */
export function answerHtml(m: ChatMessage, waiting: readonly number[] = []): string {
  const n = t.chat;
  const { text: src, lines } = m.now ?? { text: m.text, lines: null };
  return markdown(src, {
    item: (at, was) => {
      if (!was.trim()) return '';
      // Wherever it goes now, it is known by its place in the answer as it was written.
      const line = lines ? (lines[at] ?? at) : at;
      const { state, text } = lineNow(m, line, was);
      const tag = waiting.includes(line) ? ' <span class="pulse"></span>' : state ? ` <small>${esc(n.line[state])}</small>` : '';
      return `<div class="line ${state ?? ''}" data-line="${line}"><span>${itemText(text)}</span>${tag}<button type="button" class="re" title="${esc(n.reply)}" aria-label="${esc(n.reply)}">${REPLY}</button></div>`;
    },
  });
}

/** The answer that stays above. */
export function pinHtml(m: ChatMessage, waiting: readonly number[], folded: boolean): string {
  const n = t.chat;
  const last = new Map(m.marks?.map((k) => [k.line, k.state]));
  const out = [...last.values()].filter((s) => s === 'removed').length;
  const seen = last.size - out;
  const count = [seen ? n.seen(seen) : '', out ? n.removed(out) : ''].filter(Boolean).join(' · ');
  return `<header><button type="button" class="ib" data-fold aria-expanded="${!folded}" title="${esc(n.fold)}" aria-label="${esc(n.fold)}">${FOLD}</button><b>${esc(n.pinned)}</b>${count ? `<small>${esc(count)}</small>` : ''}<span class="grow"></span><button type="button" class="btn small ghost" data-unpin title="${esc(n.unpinHelp)}">${PIN}${esc(n.unpin)}</button></header>
    <div class="md" data-id="${m.id}"${folded ? ' hidden' : ''}>${answerHtml(m, waiting)}</div>`;
}

/** `pinned`: the message that is above, not to show it twice. */
export function messageHtml(m: ChatMessage, pinned = 0): string {
  const n = t.chat;
  // Nobody wrote it: its time came.
  if (m.role === 'user' && m.planned) return `<div class="msg came">${esc(`${t.agenda.came} · ${m.text}`)}</div>`;
  if (m.role === 'user') {
    const quote = m.quote ? `<blockquote>${itemText(m.quote)}</blockquote>` : ''; // one line for each
    return `<div class="msg user md">${quote}${imagesHtml(m.images ?? [])}${markdown(m.text)}</div>`;
  }
  if (m.role === 'error') {
    const buttons = [
      m.settings ? `<button type="button" class="btn small" data-settings>${esc(n.settings)}</button>` : '',
      m.can_retry ? `<button type="button" class="btn small" data-retry="${m.id}">${esc(n.retry)}</button>` : '',
    ].join('');
    return `<div class="msg error">${esc(m.text)}${buttons ? `<div class="row">${buttons}</div>` : ''}</div>`;
  }
  const rows = [
    ...(m.agenda ?? []).map(plannedHtml),
    ...m.changes.map(changeHtml),
    ...m.known.map(
      (k) =>
        `<li class="known"><div class="md">${markdown(bare(k.text))}</div><small>${esc(k.done ? n.knownDone : n.known)} ${noteBtn(k.file)}</small></li>`,
    ),
  ].join('');
  const above = m.id === pinned;
  const canPin = !above && m.text.length > SHORT;
  // At its start, where it begins to be read, and at its end.
  const pinBtn = (cls: string, label: string) =>
    canPin
      ? `<button type="button" class="${cls}" data-pin="${m.id}" title="${esc(n.pinHelp)}" aria-label="${esc(n.pin)}">${PIN}${label}</button>`
      : '';
  const said = above ? `<div class="above">${esc(n.pinnedAbove)}</div>` : `<div class="md" data-id="${m.id}">${answerHtml(m)}</div>`;
  const foot = [
    m.stopped ? `<span>${esc(n.stopped)}</span>` : '',
    m.doubts ? `<span>${esc(n.later(m.doubts))}</span>` : '',
    m.can_undo ? `<button type="button" class="linkbtn" data-undo="${m.id}">${esc(n.undo)}</button>` : '',
    m.undone ? `<span>${esc(n.undone)}</span>` : '',
    pinBtn('btn small', esc(n.pin)),
  ].join('');
  return `<div class="msg agent${m.undone ? ' undone' : ''}">${pinBtn('ib pin', '')}${m.text ? said : ''}${rows ? `<ul class="filed">${rows}</ul>` : ''}${foot ? `<div class="foot">${foot}</div>` : ''}</div>`;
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

/** What the agent asks for. `raw`: the command or the change itself instead of what it is for. */
export function permitHtml(p: ChatPermit, raw: boolean, who: string, shorten: (path: string) => string): string {
  const n = t.chat.permit;
  const side = (on: boolean, id: string, label: string) =>
    `<button type="button" data-side="${id}" aria-pressed="${on}">${esc(label)}</button>`;
  const line = (l: string) => {
    const cls = p.kind === 'change' ? { '+': 'come', '-': 'gone' }[l[0] ?? ''] : undefined;
    return cls ? `<span class="${cls}">${esc(l)}</span>` : esc(l);
  };
  // Of a change something can be told all the same, unless it was too long to come whole.
  const count = (c: string) => p.what.split('\n').filter((l) => l.startsWith(c)).length;
  const unsaid = () => (p.kind === 'change' && !p.what.endsWith('…') ? `${n.lines(count('+'), count('-'))} ${n.unsaid}` : n.unsaid);
  const answer = (id: PermitAnswer, cls: string) =>
    `<button type="button" class="btn small ${cls}" data-allow="${id}">${esc(n.answers[id])}</button>`;
  return `<section class="permit" data-permit="${p.id}" aria-label="${esc(n.asks[p.kind](who))}">
    <header><b>${esc(n.asks[p.kind](who))}</b><div class="sides" role="group" aria-label="${esc(n.sides)}">${side(!raw, 'why', n.why)}${side(raw, 'what', n.what[p.kind])}</div></header>
    ${raw ? `<pre tabindex="0">${p.what.split('\n').map(line).join('\n')}</pre>` : `<p>${itemText(p.why || unsaid())}</p>`}
    ${
      p.place
        ? `<small>${p.place
            .split('\n')
            .map((x) => esc(shorten(x)))
            .join('<br>')}</small>`
        : ''
    }
    <div class="row">${answer('yes', 'primary')}${answer('all', '')}${answer('no', 'ghost')}</div></section>`;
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
  const pin = el('pin');
  const bar = el('split');
  let V: ChatView | null = null;
  /** The lines of an answer that the next message replies to. */
  let replying: { message: number; lines: number[] } | null = null;
  /** The answer above that is on the page, and as it is painted. */
  let above = 0;
  /** The last thing said of its lines that has been shown. */
  let marked = 0;
  let abovePainted = '';
  let folded = false;
  /** Answers being written. */
  const drafts = new Map<number, string>();
  /** The user wants to file a recording and there is nothing to transcribe it with. */
  let setup = false;
  /** What is on the page: it is repainted only when it changes, not to lose what is being used. */
  let painted = '';
  /** The list of what is planned is open. */
  let planOpen = false;
  /** The reminders that have been shown. */
  let rang: readonly number[] = [];
  /** What is being asked for, since when it is seen and on which side. */
  let permit = { id: -1, at: 0, raw: false };

  const asking = (): ChatDoubt[] => (V?.ending && !V.busy ? V.doubts.filter((d) => !d.left) : []);

  function renderLive(): void {
    const live = el('live');
    if (!V?.busy) return;
    const more = V.queued ? ` · ${t.chat.queued(V.queued)}` : '';
    const said = V.partial ? `<div class="msg md">${markdown(V.partial)}</div>` : '';
    // It does nothing until it is answered.
    live.innerHTML = V.permit
      ? said
      : `${said}<div class="step"><span class="pulse"></span><span>${esc(stepText(V.step, host.shorten) + more)}</span></div>`;
  }

  /** Follows the end of the conversation unless the user has scrolled up to read. */
  function keepEnd(draw: () => void, force = false): void {
    const end = force || list.scrollHeight - list.scrollTop - list.clientHeight < 40;
    draw();
    if (end) list.scrollTop = list.scrollHeight;
  }

  // ---------- the answer above ----------

  const message = (id?: number) => V?.messages.find((m) => m.id === id);
  const lineIn = (box: Element, line?: number) =>
    line === undefined ? null : box.querySelector<HTMLElement>(`.line[data-line="${line}"]`);

  /** Where to start reading an answer that goes above: where the user was with it. */
  function whereIn(id: number): number | undefined {
    if (replying?.message === id) return replying.lines[0];
    const top = list.getBoundingClientRect().top;
    const seen = [...list.querySelectorAll<HTMLElement>(`[data-id="${id}"] .line`)].find((l) => l.getBoundingClientRect().bottom > top);
    if (seen) return Number(seen.dataset.line);
    // The window has just been opened: what is left to see to.
    const marks = message(id)?.marks ?? [];
    if (!marks.length) return undefined;
    const lines: number[] = [];
    markdown(message(id)?.text ?? '', { item: (line) => (lines.push(line), '') });
    return lines.sort((a, b) => a - b).find((l) => !marks.some((k) => k.line === l));
  }

  function renderAbove(): void {
    const m = message(V?.pin?.id);
    pin.hidden = !m;
    if (above !== m?.id) folded = false;
    bar.hidden = !m || folded;
    if (!m) {
      above = 0;
      abovePainted = '';
      pin.innerHTML = '';
      return;
    }
    const fresh = above !== m.id;
    const html = pinHtml(m, V?.pin?.waiting ?? [], folded);
    if (html === abovePainted) return;
    const at = fresh ? whereIn(m.id) : undefined;
    const was = pin.querySelector('.md')?.scrollTop ?? 0;
    above = m.id;
    abovePainted = html;
    pin.innerHTML = html;
    const box = pin.querySelector('.md');
    if (!box) return;
    box.scrollTop = was;
    const view = box.getBoundingClientRect();
    const show = (line: Element | null) => (box.scrollTop += line ? line.getBoundingClientRect().top - view.top - 8 : 0);
    if (fresh) {
      box.scrollTop = 0;
      show(lineIn(box, at));
    }
    // What has just changed is seen, to go on from there.
    const last = Math.max(0, ...(m.marks ?? []).map((k) => k.by));
    const lines = (m.marks ?? []).filter((k) => k.by === last && last > marked).map((k) => lineIn(box, k.line));
    marked = last;
    const seen = (l: Element | null) => !!l && l.getBoundingClientRect().bottom > view.top && l.getBoundingClientRect().top < view.bottom;
    if (!fresh && lines.length && !lines.some(seen)) show(lines[0] ?? null);
  }

  /** Chooses the lines the next message replies to, or none. */
  function reply(to: typeof replying): void {
    replying = to;
    const m = message(to?.message);
    const texts: string[] = [];
    if (m && to)
      for (const n of to.lines) {
        // With its number, as the agent gets it.
        const number = /^\s*(\d+[.)]\s)/.exec(m.text.split('\n')[n] ?? '')?.[1] ?? '';
        markdown(m.text, { item: (line, was) => (line === n && texts.push(number + lineNow(m, line, was).text), '') });
      }
    el('re').hidden = !texts.length;
    const said = el('re').querySelector('span');
    if (said) said.innerHTML = `<b>${esc(t.chat.replying(texts.length))}</b> ${texts.map((x) => itemText(x)).join(' · ')}`;
    for (const l of document.querySelectorAll<HTMLElement>('.line')) {
      const id = Number(l.closest<HTMLElement>('[data-id]')?.dataset.id);
      const on = id === to?.message && to.lines.includes(Number(l.dataset.line));
      l.classList.toggle('on', on);
      l.querySelector('.re')?.setAttribute('aria-pressed', String(on));
    }
  }

  /** A click on a line of an answer, wherever it is: it is chosen, or no longer. */
  function onLine(e: MouseEvent): void {
    const at = e.target as Element;
    const el = at.closest<HTMLElement>('.line');
    const id = Number(at.closest<HTMLElement>('[data-id]')?.dataset.id);
    // Selecting text to copy it is not replying.
    if (!el || !id || at.closest('a, button:not(.re)') || getSelection()?.toString()) return;
    const line = Number(el.dataset.line);
    const had = replying?.message === id ? replying.lines : [];
    const lines = had.includes(line) ? had.filter((l) => l !== line) : [...had, line].sort((a, b) => a - b);
    reply(lines.length ? { message: id, lines } : null);
    document.getElementById('q')?.focus();
  }

  function renderAgenda(v: ChatView): void {
    if (!v.agenda.length) planOpen = false;
    el('plan').hidden = !v.agenda.length;
    el('plan').setAttribute('aria-expanded', String(planOpen));
    const box = el('agenda');
    box.hidden = !planOpen;
    const at = box.querySelector('ul')?.scrollTop ?? 0;
    box.innerHTML = planOpen ? agendaHtml(v.agenda) : '';
    const ul = box.querySelector('ul');
    if (ul) ul.scrollTop = at;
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
    const asks = v.permit ? permitHtml(v.permit, permit.raw, AGENT_NAMES[host.by().agent], host.shorten) : '';
    renderAgenda(v);
    const html =
      v.messages.length || ask.length || v.busy || need || v.due.length
        ? `${v.messages.map((m) => messageHtml(m, v.pin?.id)).join('')}<div id="live"${v.busy ? '' : ' hidden'}></div>${dueHtml(v.due)}${asks}${need}${ask.length ? questionsHtml(ask, drafts) : ''}`
        : blankHtml(v);
    keepEnd(() => {
      renderAbove();
      if (painted !== html) {
        painted = html;
        list.innerHTML = html;
        fillImages(list);
      }
      if (v.busy) renderLive();
      if (replying) reply(message(replying.message) ? replying : null);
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
    const wants = v.permit && v.permit.id !== permit.id;
    if (v.permit && wants) permit = { id: v.permit.id, at: Date.now(), raw: false };
    host.areas(v.areas);
    if (v.speech.using) setup = false;
    for (const id of drafts.keys()) if (!v.doubts.some((d) => d.id === id)) drafts.delete(id);
    const rings = v.due.some((d) => !rang.includes(d.id));
    rang = v.due.map((d) => d.id);
    render(toEnd || added || rings || !!wants || asking().length > asked);
    // An answer that does not fit is read from its start, not from its end.
    const last = list.querySelector('.msg.agent:nth-last-child(1 of .msg)');
    if (added && last && !asking().length && last.clientHeight > list.clientHeight) last.scrollIntoView({ block: 'start' });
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
  const send = (text: string, lines: ChatLine[] = [], images: string[] = []) =>
    run(commands.chatSend(host.by(), text, lines, images), true);
  initSplit(bar, pin, keepEnd);

  pin.addEventListener('click', (e) => {
    const b = (e.target as Element).closest('button');
    if (b?.dataset.note) host.note(b.dataset.note);
    else if (b?.dataset.unpin !== undefined) void run(commands.chatPin(null));
    else if (b?.dataset.fold !== undefined) {
      folded = !folded;
      const at = pin.querySelector('.md')?.scrollTop ?? 0;
      render();
      const box = pin.querySelector('.md');
      if (box && !folded) box.scrollTop = at;
    } else onLine(e);
  });
  el('re')
    .querySelector('button')
    ?.addEventListener('click', () => {
      reply(null);
      el('q').focus();
    });

  list.addEventListener('click', (e) => {
    const b = (e.target as Element).closest('button');
    if (!b || b.matches('.re')) return onLine(e);
    const ds = b.dataset;
    const doubt = Number(b.closest<HTMLElement>('[data-q]')?.dataset.q);
    if (ds.side) {
      permit.raw = ds.side === 'what';
      render();
      list.querySelector<HTMLElement>('.permit [data-side][aria-pressed="true"]')?.focus({ preventScroll: true });
    } else if (ds.allow) {
      const id = Number(b.closest<HTMLElement>('[data-permit]')?.dataset.permit);
      if (Date.now() - permit.at >= TOO_SOON) void run(commands.chatPermit(id, ds.allow as PermitAnswer), true);
    } else if (ds.seen !== undefined) {
      const id = Number(b.closest<HTMLElement>('[data-due]')?.dataset.due);
      void run(commands.agendaSeen(id, ds.seen ? Number(ds.seen) : null));
    } else if (ds.settings !== undefined) settings();
    else if (ds.zoom !== undefined) b.classList.toggle('big');
    else if (ds.forget !== undefined) {
      setup = false;
      void run(commands.chatDropWaiting());
    } else if (ds.note) host.note(ds.note);
    else if (ds.pin) void run(commands.chatPin(Number(ds.pin)));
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
  el('plan').addEventListener('click', () => {
    planOpen = !planOpen;
    render();
  });
  el('agenda').addEventListener('click', (e) => {
    const id = (e.target as Element).closest<HTMLElement>('[data-unplan]')?.dataset.unplan;
    if (id) void run(commands.agendaRemove(Number(id)));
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
      painted = abovePainted = '';
      render();
    },
    busy: (): boolean => V?.busy ?? false,
    empty: (): boolean => !V?.messages.length || V.busy,
    clear: () => run(commands.chatClear(), true),
    stop: () => void commands.chatStop().catch(fail),
    /** Sends what was written; `false` if it could not be sent. */
    async send(text: string, images: string[] = []): Promise<boolean> {
      const to = replying;
      const sent = await send(
        text,
        to?.lines.map((line) => ({ message: to.message, line })),
        images,
      );
      if (sent && replying === to) reply(null);
      return sent;
    },
    /** Whether what is said can be turned into text; if not, it shows how to get it. */
    hears(): boolean {
      if (V?.speech.using) return true;
      setup = true;
      render(true);
      return false;
    },
    /** Closes the list of what is planned; `false` if it was not open. */
    closeAgenda(): boolean {
      const had = planOpen;
      planOpen = false;
      if (had) render();
      return had;
    },
    /** Stops replying to what was chosen; `false` if there was nothing. */
    dropReply(): boolean {
      const had = !!replying;
      reply(null);
      return had;
    },
    listen,
  };
}
