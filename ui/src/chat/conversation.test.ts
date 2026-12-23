import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { ChatDoubt, ChatMessage, ChatPermit, ChatView, SpeechOption } from '../lib/api';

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

import { answerHtml, initConversation, messageHtml, permitHtml, pinHtml, questionsHtml, setupHtml } from './conversation';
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
  areas: [],
  messages: [],
  pin: null,
  doubts: [],
  busy: false,
  ending: false,
  partial: '',
  step: null,
  permit: null,
  queued: 0,
  waiting: 0,
  open: false,
  agenda: [],
  due: [],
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
  quote: '',
  marks: [],
  now: null,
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
const permit = (p: Partial<ChatPermit> = {}): ChatPermit => ({
  id: 1,
  kind: 'run',
  why: 'Deletes the compiled files of Shop.',
  place: 'C:\\shop',
  what: 'rm -r dist && echo <img src=x>',
  ...p,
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

  it('what the user writes has its format, with the line it replies to', () => {
    document.body.innerHTML = messageHtml(message({ role: 'user', quote: '**Shop:** pay', text: '- **a**\n- <img src=x>' }));
    expect(document.querySelector('blockquote b')?.textContent).toBe('Shop:');
    expect(document.querySelectorAll('.user li')).toHaveLength(2);
    expect(document.querySelector('.user li b')?.textContent).toBe('a');
    expect(document.querySelector('img')).toBeNull();
  });

  it('of a line, the last thing said counts, with the last text it had', () => {
    const mark = (state: 'changed' | 'done' | 'answered', text = '') => ({ line: 0, state, text, by: 1, to: null, first: false });
    document.body.innerHTML = answerHtml(message({ text: '- pay', marks: [mark('changed', 'pay <b>now'), mark('done')] }));
    expect(document.querySelector('.line.done > span')?.textContent).toBe('pay <b>now');
    document.body.innerHTML = answerHtml(message({ text: '- pay', marks: [mark('done'), mark('answered')] }));
    expect(document.querySelector('.line.done')).toBeNull();
  });

  it('a line that has moved is still the same one, and what was taken out is only counted', () => {
    const mark = (line: number, state: 'moved' | 'removed') => ({ line, state, text: '', by: 1, to: null, first: false });
    const m = message({
      text: '**A**\n1. pay\n2. ship\n\n**B**\n3. call',
      marks: [mark(5, 'moved'), mark(2, 'removed')],
      now: { text: '**A**\n1. pay\n3. call\n', lines: [0, 1, 5, 3] },
    });
    document.body.innerHTML = pinHtml(m, [], false);
    const shown = [...document.querySelectorAll<HTMLElement>('.line')];
    expect(shown.map((l) => [l.dataset.line, l.textContent])).toEqual([
      ['1', 'pay'],
      ['5', 'call Moved'],
    ]);
    expect(shown[1]?.closest('li')?.getAttribute('value')).toBe('3');
    expect(document.querySelector('header small')?.textContent).toBe('1 seen to · 1 taken out');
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

  it('what is asked for is told in words, and the command is on the other side', () => {
    const show = (p: ChatPermit, raw: boolean) => (document.body.innerHTML = permitHtml(p, raw, 'Codex', (x) => x));
    show(permit(), false);
    expect(document.querySelector('.permit b')?.textContent).toBe('Codex wants to run a command');
    expect(document.querySelector('.permit p')?.textContent).toBe('Deletes the compiled files of Shop.');
    expect(document.querySelector('.permit')?.textContent).not.toContain('rm -r');
    show(permit(), true);
    expect(document.querySelector('.permit pre')?.textContent).toBe('rm -r dist && echo <img src=x>');
    expect(document.querySelector('.permit p, .permit img')).toBeNull();
    // Without an explanation, it is said: the command still has to be looked for.
    show(permit({ why: '' }), false);
    expect(document.querySelector('.permit p')?.textContent).toContain('did not say what it is for');
    expect(document.querySelector('.permit')?.textContent).not.toContain('rm -r');
    show(permit({ kind: 'change', why: '', what: '- a\n+ b\n+ c' }), false);
    expect(document.querySelector('.permit p')?.textContent).toContain('Lines it adds: 2. Lines it takes out: 1.');
    show(permit({ kind: 'change', what: '- a\n+ b\n  c' }), true);
    expect([document.querySelector('.gone')?.textContent, document.querySelector('.come')?.textContent]).toEqual(['- a', '+ b']);
    expect(document.querySelector('.permit pre')?.textContent).toBe('- a\n+ b\n  c');
  });

  it('a README is named with its folder', () => {
    document.body.innerHTML = messageHtml(message({ known: [{ file: 'Work/Shop/README.md', text: 'x', done: false }] }));
    expect(document.querySelector('.note')?.textContent).toBe('Shop/README');
  });
});

describe('the conversation', () => {
  const by = { agent: 'codex' as const, account: '', model: '', mode: 'ask' as const };
  const said: string[] = [];
  const opened: string[] = [];
  async function start(v: ChatView) {
    document.body.innerHTML = /<body>([\s\S]*)<script/.exec(page)?.[1] ?? '';
    back.view = v;
    const chat = initConversation({
      by: () => by,
      notice: (x) => said.push(x),
      shorten: (x) => x,
      changed: () => undefined,
      note: (x) => opened.push(x),
      areas: () => undefined,
    });
    await flush();
    back.calls = [];
    return chat;
  }
  const end = () => document.querySelector<HTMLButtonElement>('#end');
  beforeEach(() => {
    back.calls = [];
    said.length = opened.length = 0;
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

  it('what the agent asks for waits for an answer, and each one starts in words', async () => {
    const clock = vi.spyOn(Date, 'now').mockReturnValue(1000);
    await start(view({ busy: true, permit: permit() }));
    expect(document.querySelector('.step')).toBeNull();
    // Meant for what was there before.
    click('[data-allow="yes"]');
    expect(back.calls).toEqual([]);
    clock.mockReturnValue(2000);
    click('[data-side="what"]');
    expect(document.querySelector('.permit pre')?.textContent).toContain('rm -r dist');
    expect((document.activeElement as HTMLElement).dataset.side).toBe('what');
    back.live({ partial: 'more', step: null });
    expect(document.querySelector('.permit pre')).not.toBeNull();
    click('[data-allow="yes"]');
    back.emit(view({ busy: true, permit: permit({ id: 2 }) }));
    expect(document.querySelector('.permit pre')).toBeNull();
    clock.mockReturnValue(3000);
    click('[data-allow="no"]');
    expect(back.calls).toEqual([
      ['chatPermit', 1, 'yes'],
      ['chatPermit', 2, 'no'],
    ]);
    back.emit(view({ busy: true }));
    expect(document.querySelector('.permit')).toBeNull();
    expect(document.querySelector('.step')?.textContent).toContain('Thinking…');
    clock.mockRestore();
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

  const LIST = 'To do:\n1. **Shop:** pay\n2. see [[Garden plan]]\n3. ship';
  const lines = (box: string) => [...document.querySelectorAll<HTMLElement>(`${box} .line`)];

  it('a click on some lines replies to them, and only the next message', async () => {
    const chat = await start(view({ messages: [message({ id: 5, text: LIST })] }));
    lines('#log')[0]?.click();
    expect(document.querySelector<HTMLElement>('#re')?.hidden).toBe(false);
    expect(document.querySelector('#re span')?.textContent).toBe('Replying to: 1. Shop: pay');
    expect(lines('#log')[0]?.classList.contains('on')).toBe(true);
    // Several can be chosen, in any order, and another click takes one out.
    lines('#log')[2]?.click();
    lines('#log')[1]?.click();
    expect(document.querySelector('#re b')?.textContent).toBe('Replying to 3 points:');
    lines('#log')[1]?.click();
    expect(lines('#log').map((l) => l.classList.contains('on'))).toEqual([true, false, true]);
    // They are still chosen when something else arrives.
    back.emit(view({ busy: true, messages: [message({ id: 5, text: LIST })] }));
    expect(lines('#log')[0]?.classList.contains('on')).toBe(true);
    back.view = view({ messages: [message({ id: 5, text: LIST })] });
    await chat.send('on Friday');
    await chat.send('and hello');
    expect(back.calls).toEqual([
      [
        'chatSend',
        by,
        'on Friday',
        [
          { message: 5, line: 1 },
          { message: 5, line: 3 },
        ],
        [],
      ],
      ['chatSend', by, 'and hello', [], []],
    ]);
    expect(document.querySelector<HTMLElement>('#re')?.hidden).toBe(true);
    lines('#log')[2]?.click();
    lines('#log')[2]?.click();
    expect(document.querySelector<HTMLElement>('#re')?.hidden).toBe(true);
    lines('#log')[2]?.click();
    expect([chat.dropReply(), chat.dropReply()]).toEqual([true, false]);
  });

  it('a link to a note opens it, without replying to its line', async () => {
    await start(view({ messages: [message({ id: 5, text: LIST })] }));
    click('.line [data-note]');
    expect(opened).toEqual(['Garden plan']);
    expect(document.querySelector<HTMLElement>('#re')?.hidden).toBe(true);
  });

  it('the answer in view stays above and its lines change there', async () => {
    const m = message({ id: 5, text: LIST });
    await start(view({ messages: [m], pin: { id: 5, waiting: [1] } }));
    expect(document.querySelector('#log')?.textContent).toContain('pinned to the top');
    expect(lines('#log')).toHaveLength(0);
    expect(lines('#pin').map((l) => !!l.querySelector('.pulse'))).toEqual([true, false, false]);
    const marks = [
      { line: 1, state: 'changed' as const, text: '**Shop:** pay on Friday', by: 7, to: null, first: false },
      { line: 3, state: 'done' as const, text: '', by: 7, to: null, first: false },
    ];
    back.emit(view({ messages: [{ ...m, marks }, message({ id: 7, text: 'Done.' })], pin: { id: 5, waiting: [] } }));
    expect(lines('#pin').map((l) => l.textContent)).toEqual(['Shop: pay on Friday Changed', 'see Garden plan', 'ship Done']);
    expect(document.querySelector('#pin header')?.textContent).toContain('2 seen to');
    click('#pin [data-fold]');
    expect(document.querySelector<HTMLElement>('#pin .md')?.hidden).toBe(true);
    click('#pin [data-unpin]');
    expect(back.calls).toEqual([['chatPin', null]]);
    back.emit(view({ messages: [{ ...m, marks }] }));
    expect(document.querySelector<HTMLElement>('#pin')?.hidden).toBe(true);
    expect(lines('#log')).toHaveLength(3);
  });

  it('goes to the line that has just changed when it is out of sight', async () => {
    // Ten lines of 20 px, of which 60 px are seen.
    const text = Array.from({ length: 10 }, (_, i) => `- line ${i}`).join('\n');
    const rect = vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(function (this: Element) {
      const box = this.closest('#pin .md');
      const top = this.matches('.line') && box ? Number((this as HTMLElement).dataset.line) * 20 - box.scrollTop : 0;
      return { top, bottom: top + (this.matches('.line') ? 20 : 60) } as DOMRect;
    });
    const at = () => document.querySelector('#pin .md')?.scrollTop;
    const mark = (line: number, by: number) => ({ line, state: 'done' as const, text: '', by, to: null, first: false });
    const show = (...marks: ReturnType<typeof mark>[]) =>
      back.emit(view({ messages: [message({ id: 5, text, marks })], pin: { id: 5, waiting: [] } }));
    await start(view({ messages: [message({ id: 5, text })], pin: { id: 5, waiting: [] } }));
    show(mark(1, 7));
    expect(at()).toBe(0);
    show(mark(1, 7), mark(6, 8));
    expect(at()).toBe(6 * 20 - 8);
    rect.mockRestore();
  });

  it('a long answer can be put above by hand', async () => {
    await start(view({ messages: [message({ id: 5, text: 'x'.repeat(300) }), message({ id: 6, text: 'short' })] }));
    // At its start and at its end; a short one has nothing to keep in view.
    expect([...document.querySelectorAll<HTMLElement>('[data-pin]')].map((b) => b.dataset.pin)).toEqual(['5', '5']);
    click('[data-pin="5"]');
    expect(back.calls).toEqual([['chatPin', 5]]);
  });

  it('images go with the message, and each one is asked for once', async () => {
    const chat = await start(view());
    const shown = view({ messages: [message({ id: 5, role: 'user', images: ['a.png'] })] });
    back.view = shown;
    await chat.send('', ['data:image/png;base64,AA']);
    expect(back.calls).toEqual([
      ['chatSend', by, '', [], ['data:image/png;base64,AA']],
      ['chatImage', 'a.png'],
    ]);
    back.emit(view({ messages: [...shown.messages, message({ id: 6, text: 'A cat.' })] }));
    await flush();
    expect(back.calls).toHaveLength(2);
    expect(document.querySelector('.user [data-image="a.png"]')?.hasAttribute('src')).toBe(true);
    click('.user [data-zoom]');
    expect(document.querySelector('.user .shot')?.classList.contains('big')).toBe(true);
  });

  it('the bar shares the height with the answer above, and only while it is unfolded', async () => {
    localStorage.clear();
    await start(view({ messages: [message({ id: 5, text: LIST })] }));
    const bar = document.querySelector<HTMLElement>('#split');
    const pin = document.querySelector<HTMLElement>('#pin');
    if (!bar || !pin) throw new Error('no bar');
    expect(bar.hidden).toBe(true);
    back.emit(view({ messages: [message({ id: 5, text: LIST })], pin: { id: 5, waiting: [] } }));
    expect(bar.hidden).toBe(false);
    // The window is 768 px tall; the answer takes 300 and has 200 more out of sight.
    Object.defineProperty(pin, 'offsetHeight', { value: 300 });
    Object.defineProperty(pin.querySelector('.md'), 'scrollHeight', { value: 200 });
    bar.setPointerCapture = () => undefined;
    const mouse = (type: string, clientY: number) => bar.dispatchEvent(new MouseEvent(type, { clientY, button: 0, bubbles: true }));
    const share = () => pin.style.getPropertyValue('--share');
    mouse('pointermove', 100);
    expect(share()).toBe('');
    mouse('pointerdown', 0);
    mouse('pointermove', 384);
    expect(share()).toBe('50.0vh');
    // Never past what the answer needs, nor so small that it is not seen.
    mouse('pointermove', 700);
    expect(share()).toBe('65.1vh');
    mouse('pointermove', 5);
    expect(share()).toBe('12.0vh');
    mouse('pointermove', 384);
    mouse('lostpointercapture', 384);
    mouse('pointermove', 100);
    expect([share(), localStorage.getItem('vertice:chat-split')]).toEqual(['50.0vh', '0.500']);
    mouse('dblclick', 0);
    expect([share(), localStorage.getItem('vertice:chat-split')]).toEqual(['', null]);
    click('#pin [data-fold]');
    expect(bar.hidden).toBe(true);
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

  it('shows what is planned and what has rung', async () => {
    await start(view());
    const item = {
      id: 5,
      kind: 'remind',
      text: 'pay',
      at: '2026-12-24T15:00',
      every: 'once',
      days: [] as number[],
      day: 0,
      area: null,
    } as const;
    back.emit(view({ agenda: [item], due: [{ id: 9, text: 'call Ana', at: '2026-12-23T15:00', item: 0 }] }));
    await flush();
    expect(document.querySelector('.due')?.textContent).toContain('call Ana');
    expect(document.querySelector<HTMLElement>('#agenda')?.hidden).toBe(true);
    click('#plan');
    expect(document.querySelector('#agenda')?.textContent).toContain('pay');
    back.calls = [];
    click('[data-unplan]');
    click('.due [data-seen="10"]');
    click('.due [data-seen=""]');
    await flush();
    expect(back.calls).toEqual([
      ['agendaRemove', 5],
      ['agendaSeen', 9, 10],
      ['agendaSeen', 9, null],
    ]);
    // With nothing planned there is nothing to open.
    back.emit(view());
    expect(document.querySelector<HTMLElement>('#plan')?.hidden).toBe(true);
    expect(document.querySelector<HTMLElement>('#agenda')?.hidden).toBe(true);
    expect(messageHtml(message({ role: 'user', planned: 'do', text: 'what is <b>left' }))).toContain('what is &lt;b&gt;left');
  });
});
