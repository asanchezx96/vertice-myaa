import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { ChatDoubt, ChatMessage, ChatView, SpeechOption } from '../lib/api';

// The backend: what each command was called with, and the view it gives back.
const back = vi.hoisted((): { view: unknown; calls: [string, ...unknown[]][]; emit: (v: unknown) => void; live: (v: unknown) => void } => ({
  view: null,
  calls: [],
  emit: () => undefined,
  live: () => undefined,
}));
vi.mock('../lib/api', () => ({
  errorText: (e: unknown) => String(e),
  events: {
    chat: { listen: (cb: (e: { payload: unknown }) => void) => void (back.emit = (v) => cb({ payload: v })) },
    chatLive: { listen: (cb: (e: { payload: unknown }) => void) => void (back.live = (v) => cb({ payload: v })) },
  },
  commands: new Proxy(
    {},
    {
      get:
        (_, name: string) =>
        (...a: unknown[]) => (back.calls.push([name, ...a]), Promise.resolve(back.view)),
    },
  ),
}));

import { initConversation, messageHtml, questionsHtml, setupHtml } from './conversation';
import page from '../../chat.html?raw';

Element.prototype.scrollIntoView = () => undefined; // jsdom does not have it

let n = 0;
const option = (id: string, best = false): SpeechOption => ({
  id,
  best,
  gpu: id === 'best-gpu',
  download_mb: 1500,
  minutes: 2,
  measured: false,
});
const view = (v: Partial<ChatView> = {}): ChatView => ({
  n: ++n,
  place: { path: 'C:\\notes', name: 'notes', obsidian: false },
  found: [],
  messages: [],
  doubts: [],
  busy: false,
  ending: false,
  partial: '',
  step: null,
  queued: 0,
  waiting: 0,
  open: false,
  speech: {
    using: '',
    installing: '',
    error: '',
    machine: { cpu: 'CPU', threads: 8, ram_gb: 16, gpu: '', vram_gb: 0, driver: 0, free_gb: 90 },
    options: [option('best'), option('light', true)],
  },
  ...v,
});
const message = (m: Partial<ChatMessage>): ChatMessage => ({
  id: 1,
  role: 'agent',
  text: '',
  at: 0,
  changes: [],
  known: [],
  doubts: 0,
  can_undo: false,
  undone: false,
  stopped: false,
  can_retry: false,
  settings: false,
  ...m,
});
const doubt = (id: number, options: string[] = []): ChatDoubt => ({
  id,
  note: `note ${id}`,
  question: `where ${id}?`,
  options,
  day: '2026-12-22',
  left: false,
});
const flush = () => new Promise((r) => setTimeout(r));
const click = (sel: string) => document.querySelector<HTMLElement>(sel)?.click();

describe('what is shown', () => {
  it('each change says where it went, and nothing in it becomes HTML', () => {
    const html = messageHtml(
      message({
        can_undo: true,
        doubts: 2,
        changes: [{ kind: 'added', file: 'Work/<b>Shop.md', text: '- [ ] **Pay** <img src=x>', project: 'Shop' }],
        known: [{ file: 'Tasks.md', text: '- [x] Call Ana', done: true }],
      }),
    );
    document.body.innerHTML = html;
    expect(document.querySelector('img')).toBeNull();
    expect(document.querySelector('.added b')?.textContent).toBe('Pay');
    expect(document.querySelector<HTMLElement>('.added .note')?.dataset.note).toBe('Work/<b>Shop.md');
    expect(document.querySelector<HTMLElement>('[data-check]')?.dataset.text).toBe('**Pay** <img src=x>');
    expect(document.querySelector('.known')?.textContent).toContain('Call Ana');
    expect(document.querySelector('.foot')?.textContent).toContain('2 questions');
    expect(document.querySelector('[data-undo="1"]')).not.toBeNull();
  });

  it('a chosen option is in its button and a written answer in the box', () => {
    document.body.innerHTML = questionsHtml(
      [doubt(1, ['A', 'B']), doubt(2, ['C'])],
      new Map([
        [1, 'B'],
        [2, 'mine'],
      ]),
    );
    expect([...document.querySelectorAll('[aria-pressed="true"]')].map((b) => b.textContent)).toEqual(['B']);
    expect([...document.querySelectorAll('input')].map((i) => i.value)).toEqual(['', 'mine']);
  });

  it('tells what suits the computer to transcribe recordings', () => {
    document.body.innerHTML = setupHtml(view({ waiting: 2 }));
    expect(document.body.textContent).toContain('With the processor, light');
    expect(document.body.textContent).toContain('2 recordings');
    expect(document.querySelector('[data-settings]')).not.toBeNull();
    document.body.innerHTML = setupHtml(view({ speech: { ...view().speech, installing: 'Downloading…' } }));
    expect(document.querySelector('.step')?.textContent).toContain('Downloading…');
  });

  it('a README is named with its folder', () => {
    document.body.innerHTML = messageHtml(message({ known: [{ file: 'Work/Shop/README.md', text: 'x', done: false }] }));
    expect(document.querySelector('.note')?.textContent).toBe('Shop/README');
  });
});

describe('the conversation', () => {
  const by = { agent: 'codex' as const, account: '', model: '' };
  const said: string[] = [];
  async function start(v: ChatView) {
    document.body.innerHTML = /<body>([\s\S]*)<script/.exec(page)?.[1] ?? '';
    back.view = v;
    const chat = initConversation({ by: () => by, notice: (x) => said.push(x), shorten: (x) => x, changed: () => undefined });
    await flush();
    back.calls = [];
    return chat;
  }
  const end = () => document.querySelector<HTMLButtonElement>('#end');
  beforeEach(() => {
    back.calls = [];
    said.length = 0;
  });

  it('says at the start what can be written, and where to choose the folder of the notes', async () => {
    const chat = await start(view({ place: null }));
    expect(document.querySelector('.blank')).not.toBeNull();
    expect(chat.empty()).toBe(true);
    click('[data-settings]');
    expect(back.calls).toEqual([['chatSettings']]);
    back.emit(view());
    expect(document.querySelector('[data-settings]')).toBeNull();
  });

  it('shows the answer as it is written and what the agent is doing', async () => {
    const chat = await start(view({ busy: true, queued: 1, messages: [message({ role: 'user', text: 'where is it?' })] }));
    expect(chat.busy()).toBe(true);
    expect(document.querySelector('.step')?.textContent).toBe('Thinking… · 1 more waiting');
    back.live({ partial: 'It is in **a.ts**', step: { kind: 'read', detail: 'shop\\a.ts' } });
    expect(document.querySelector('#live b, #live strong')?.textContent).toBe('a.ts');
    expect(document.querySelector('.step')?.textContent).toContain('Reading shop\\a.ts');
    back.live({ partial: '', step: { kind: 'filing', detail: '' } });
    expect(document.querySelector('.step')?.textContent).toContain('Filing your notes…');
    back.emit(view({ messages: [message({ role: 'user', text: 'where is it?' }), message({ id: 2, text: 'Done' })] }));
    back.live({ partial: 'late', step: null });
    expect(document.querySelector<HTMLElement>('#live')?.hidden).toBe(true);
    expect(document.querySelector('#log')?.textContent).not.toContain('late');
  });

  it('there is only something to finish when something was filed or left to ask', async () => {
    await start(view({ messages: [message({ text: 'Only an answer' })] }));
    expect(end()?.hidden).toBe(true);
    back.emit(view({ open: true }));
    expect(end()?.hidden).toBe(false);
    back.emit(view({ doubts: [doubt(1), doubt(2)] }));
    expect(end()?.textContent).toContain('2 questions');
    expect(document.querySelector('.questions')).toBeNull();
    click('#end');
    expect(back.calls).toEqual([['chatFinish']]);
  });

  it('asks at the end only, and leaves what is not answered', async () => {
    await start(view({ ending: true, busy: true, doubts: [doubt(1, ['A', 'B']), doubt(2)] }));
    expect(document.querySelector('.questions')).toBeNull();
    back.emit(view({ ending: true, doubts: [doubt(1, ['A', 'B']), doubt(2), { ...doubt(3), left: true }] }));
    expect(document.querySelectorAll('fieldset')).toHaveLength(2);
    click('[data-opt="B"]');
    document.querySelector('form.questions')?.dispatchEvent(new Event('submit', { cancelable: true, bubbles: true }));
    expect(back.calls).toEqual([['chatAnswer', by, [{ id: 1, text: 'B' }], true]]);
  });

  it('a question can be dropped, or all of them left', async () => {
    await start(view({ ending: true, doubts: [doubt(1), doubt(2)] }));
    click('[data-drop="2"]');
    click('[data-leave]');
    expect(back.calls).toEqual([
      ['chatAnswer', by, [{ id: 2, text: '' }], false],
      ['chatAnswer', by, [], true],
    ]);
  });

  it('what is typed in an answer is not lost when something else arrives', async () => {
    const v = { ending: true, doubts: [doubt(1)] };
    await start(view(v));
    const box = document.querySelector<HTMLInputElement>('.questions input');
    if (box) box.value = 'in the shop';
    box?.dispatchEvent(new Event('input', { bubbles: true }));
    back.emit(view({ ...v, waiting: 1 }));
    expect(document.querySelector<HTMLInputElement>('.questions input')?.value).toBe('in the shop');
  });

  it('what failed can be tried again, or set up', async () => {
    await start(view({ messages: [message({ id: 9, role: 'error', text: 'no', can_retry: true, settings: true })] }));
    click('[data-retry="9"]');
    click('.error [data-settings]');
    expect(back.calls).toEqual([['chatRetry', by, 9], ['chatSettings']]);
  });

  it('an older view that arrives late is ignored', async () => {
    const chat = await start(view());
    const old = view({ busy: true });
    back.emit(view({ messages: [message({ text: 'new' })] }));
    back.emit(old);
    expect(document.querySelector('#log')?.textContent).toContain('new');
    expect(chat.busy()).toBe(false);
  });

  it('asks in the same chat whether a note is already in the code', async () => {
    await start(view({ messages: [message({ changes: [{ kind: 'added', file: 'a.md', text: '- Gift cards', project: 'Shop' }] })] }));
    click('[data-check]');
    expect(back.calls[0]?.slice(0, 2)).toEqual(['chatSend', by]);
    expect(back.calls[0]?.[2]).toMatch(/Shop[\s\S]*Gift cards/);
  });

  it('a recording with nothing to transcribe it says what to install and where', async () => {
    const chat = await start(view());
    click('#rec');
    expect(back.calls).toEqual([]);
    click('.setup [data-settings]');
    expect(back.calls).toEqual([['chatSettings']]);
    back.view = view({ waiting: 1 });
    await chat.listen(['C:\\a.mp3']);
    expect(document.querySelector('.setup')?.textContent).toContain('1 recording');
    back.emit(view({ speech: { ...view().speech, using: 'light' } }));
    expect(document.querySelector('.setup')).toBeNull();
  });
});
