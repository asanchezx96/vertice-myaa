import { beforeEach, describe, expect, it, vi } from 'vitest';

const back = vi.hoisted((): { notes: Record<string, string>; calls: unknown[][]; fail: string } => ({ notes: {}, calls: [], fail: '' }));
vi.mock('../lib/api', () => ({
  errorText: (e: unknown) => String(e),
  commands: {
    noteList: () => Promise.resolve(Object.keys(back.notes).map((path) => ({ path, at: 0, log: false }))),
    noteRead: (name: string) => {
      const path = Object.keys(back.notes).find((p) => p === name || p.endsWith(`${name}.md`));
      return path ? Promise.resolve({ path, text: back.notes[path] }) : Promise.reject(new Error('none'));
    },
    noteSave: (path: string, text: string, was: string) => {
      back.calls.push([path, text, was]);
      if (back.fail) return Promise.reject(new Error(back.fail));
      back.notes[path] = text;
      return Promise.resolve({ path, text });
    },
    noteOpen: (path: string) => (back.calls.push(['open', path]), Promise.resolve(null)),
  },
}));

import { initNotes, noteHtml, tick } from './notes';
import page from '../../chat.html?raw';

const flush = () => new Promise((r) => setTimeout(r));
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element type
const $ = <T extends HTMLElement = HTMLElement>(s: string) => document.querySelector<T>(s);

describe('a note', () => {
  it('is shown without its properties, and each task keeps its line', () => {
    document.body.innerHTML = noteHtml('---\ntags: x\n---\n# Shop\n\n- [ ] pay\n- [x] ship\n- plain');
    expect(document.body.textContent).not.toContain('tags');
    expect($('.h1')?.textContent).toBe('Shop');
    expect([...document.querySelectorAll<HTMLInputElement>('input')].map((i) => [i.dataset.line, i.checked, i.disabled])).toEqual([
      ['5', false, false],
      ['6', true, false],
    ]);
  });

  it('ticks only the task of that line', () => {
    const text = '- [ ] a\n  1. [x] b [ ]\nno [ ]';
    expect([tick(text, 0), tick(text, 1), tick(text, 2), tick(text, 9)]).toEqual([
      '- [x] a\n  1. [x] b [ ]\nno [ ]',
      '- [ ] a\n  1. [ ] b [ ]\nno [ ]',
      text,
      `${text}${'\n'.repeat(7)}`,
    ]);
  });
});

describe('the notes over the conversation', () => {
  const said: string[] = [];
  let area = '';
  Element.prototype.scrollIntoView = () => undefined;
  const press = (what: string) => ($(`[data-do="${what}"]`)?.click(), flush());
  function start() {
    document.body.innerHTML = /<body>([\s\S]*)<script/.exec(page)?.[1] ?? '';
    return initNotes({ notice: (x) => said.push(x), area: () => area, closed: () => undefined });
  }
  beforeEach(() => {
    back.notes = { 'Work/Shop.md': '# Shop\n- [ ] pay\n\nsee [[Plan]]', 'Plan.md': 'the plan' };
    back.calls = [];
    back.fail = '';
    said.length = 0;
    area = '';
    localStorage.clear();
  });

  it('opens one, follows its links and goes back the same way', async () => {
    const notes = start();
    expect(notes.back()).toBe(false);
    await notes.open('Shop');
    expect([$('#note')?.hidden, $('#note header b')?.textContent, $('#ask')?.hasAttribute('inert')]).toEqual([false, 'Shop', true]);
    $('#note [data-note="Plan"]')?.click();
    await flush();
    expect($('#note article')?.textContent).toBe('the plan');
    notes.back();
    await flush();
    expect($('#note header b')?.textContent).toBe('Shop');
    expect([notes.back(), $('#note')?.hidden, $('#ask')?.hasAttribute('inert')]).toEqual([true, true, false]);
    await notes.open('Nothing');
    expect([$('#note')?.hidden, said.at(-1)]).toEqual([true, 'Error: none']);
  });

  it('writes what is ticked, and what is changed when it is saved', async () => {
    const notes = start();
    await notes.open('Shop');
    $('#note input[data-line]')?.click();
    await flush();
    expect(back.notes['Work/Shop.md']).toContain('- [x] pay');
    await press('edit');
    const box = $<HTMLTextAreaElement>('#note textarea');
    if (box) box.value = 'new';
    // Nothing written is lost on the way out.
    notes.back();
    expect([$('#note textarea')?.hidden, said.at(-1)]).toEqual([false, 'There are changes not saved yet: save them or discard them.']);
    await press('save');
    expect([back.notes['Work/Shop.md'], $('#note article')?.textContent, $('#note article')?.hidden]).toEqual(['new', 'new', false]);
    expect(back.calls.at(-1)?.[2]).toContain('- [x] pay');
  });

  it('when it cannot be written, what was typed is still there', async () => {
    const notes = start();
    await notes.open('Shop');
    back.fail = 'changed';
    $('#note input[data-line]')?.click();
    await flush();
    expect($<HTMLInputElement>('#note input[data-line]')?.checked).toBe(false);
    await press('edit');
    const box = $<HTMLTextAreaElement>('#note textarea');
    if (box) box.value = 'mine';
    await press('save');
    expect([box?.value, box?.hidden, said.at(-1)]).toEqual(['mine', false, 'Error: changed']);
    await press('discard');
    expect($('#note article')?.textContent).toContain('pay');
  });

  it('is read again when it changes somewhere else, but not while it is being changed', async () => {
    const notes = start();
    await notes.open('Plan');
    back.notes['Plan.md'] = 'another plan';
    await notes.refresh();
    expect($('#note article')?.textContent).toBe('another plan');
    await press('edit');
    back.notes['Plan.md'] = 'one more';
    await notes.refresh();
    expect($<HTMLTextAreaElement>('#note textarea')?.value).toBe('another plan');
  });

  it('any of them can be found and opened', async () => {
    const notes = start();
    await notes.find();
    const q = $<HTMLInputElement>('.find input');
    if (q) q.value = 'shop';
    q?.dispatchEvent(new Event('input'));
    q?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
    await flush();
    expect($('#note header b')?.textContent).toBe('Shop');
    await press('out');
    expect(back.calls).toEqual([['open', 'Work/Shop.md']]);
  });

  it('one folder at a time, with the mouse or with the keyboard', async () => {
    back.notes = { 'Work/Shop.md': 'x', 'Home/Bills.md': 'y' };
    const notes = start();
    await notes.find();
    const q = $<HTMLInputElement>('.find input');
    const press = (key: string) => q?.dispatchEvent(new KeyboardEvent('keydown', { key }));
    const shown = () => [...document.querySelectorAll('.find b')].map((b) => b.textContent);
    expect([$('#note header b')?.textContent, shown()]).toEqual(['Your notes', ['Home', 'Work']]);
    expect($('.find [aria-selected="true"]')).toBeNull();
    $('.find [data-dir="Work"]')?.click();
    expect(shown()).toEqual(['Home', 'Work', 'Shop']);
    press('ArrowLeft');
    expect(shown()).toEqual(['Home', 'Work']);
    press('ArrowUp');
    press('Enter');
    expect(shown()).toEqual(['Home', 'Bills', 'Work']);
    $('.find [data-note]')?.dispatchEvent(new MouseEvent('mousemove', { bubbles: true }));
    expect([...document.querySelectorAll('.find [aria-selected="true"] b')].map((b) => b.textContent)).toEqual(['Bills']);
    // It is as it was left, with the folder of the company the chat is about.
    notes.back();
    area = 'work';
    await notes.find();
    expect(shown()).toEqual(['Home', 'Bills', 'Work', 'Shop']);
  });
});
