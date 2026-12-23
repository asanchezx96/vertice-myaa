import { beforeEach, describe, expect, it } from 'vitest';

import type { EntryView } from '../bindings';
import {
  areaNamed,
  areasOf,
  askAbout,
  CHAT_PREFS_KEY,
  DEFAULT_CHAT,
  inProject,
  loadChatPrefs,
  mentionOf,
  saveChatPrefs,
  takeAbout,
} from './chatPrefs';

describe('chat preferences', () => {
  beforeEach(() => localStorage.clear());

  it('defaults when nothing or garbage is saved', () => {
    expect(loadChatPrefs()).toEqual(DEFAULT_CHAT);
    localStorage.setItem(CHAT_PREFS_KEY, '{not json');
    expect(loadChatPrefs()).toEqual(DEFAULT_CHAT);
    localStorage.setItem(CHAT_PREFS_KEY, JSON.stringify({ agent: 'other', account: 3, models: { claude: 7 }, mode: 'all' }));
    expect(loadChatPrefs()).toEqual(DEFAULT_CHAT);
  });

  it('round-trips, with one model per agent', () => {
    const p = {
      account: 'c1',
      agent: 'codex' as const,
      models: { claude: '', codex: 'gpt-6', gemini: '' },
      area: 'Shop',
      mode: 'read' as const,
    };
    saveChatPrefs(p);
    expect(loadChatPrefs()).toEqual(p);
  });

  it('the project the chat is opened about is read once', () => {
    askAbout('Shop');
    expect([takeAbout(), takeAbout()]).toEqual(['Shop', '']);
  });

  it('a mention is an @ right before the caret, until a space', () => {
    const at = (text: string, caret = text.length) => mentionOf(text, caret);
    expect(at('@')).toEqual({ from: 0, word: '' });
    expect(at('what is left in @Gam')).toEqual({ from: 16, word: 'gam' });
    expect(at('in @gam it fails', 7)).toEqual({ from: 3, word: 'gam' });
    for (const no of ['', 'hi', '@gam what', 'a@b.c']) expect(at(no)).toBeNull();
  });

  it('shortens the paths of a project', () => {
    const all = ['C:\\p', 'C:\\p\\app\\team.code-workspace', ''];
    expect(inProject('c:\\P\\app\\src\\a.ts', all)).toBe('app\\src\\a.ts');
    expect(inProject('C:\\p\\app2\\a.ts', all)).toBe('p\\app2\\a.ts');
    expect(inProject('C:\\p\\app', all)).toBe('app');
    expect(inProject('D:\\x\\a.ts', all)).toBe('D:\\x\\a.ts');
    expect(inProject('main', all)).toBe('main');
  });
});

describe('what the chat is about', () => {
  const entry = (path: string) => ({ path }) as EntryView;
  const entries = [entry('C:\\shop'), entry('C:\\Till'), entry('C:\\home')];

  it('can be a group of projects or a main folder of the notes, once each', () => {
    expect(areasOf(['SHOP', 'Home'], ['Café', 'home', 'Shop'])).toEqual(['SHOP', 'Home', 'Café']);
  });

  it('goes with its projects, and is nothing when it is no longer there', () => {
    const cats = { 'c:\\shop': 'SHOP', 'c:\\till': 'SHOP', 'c:\\home': 'Home' };
    const areas = ['SHOP', 'Home', 'Café'];
    expect(areaNamed('shop', areas, cats, entries)).toEqual({ name: 'SHOP', projects: ['C:\\shop', 'C:\\Till'] });
    expect(areaNamed('Café', areas, cats, entries)).toEqual({ name: 'Café', projects: [] });
    expect([areaNamed('', areas, cats, entries), areaNamed('Gone', areas, cats, entries)]).toEqual([null, null]);
  });
});
