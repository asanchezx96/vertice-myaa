import { beforeEach, describe, expect, it } from 'vitest';

import { CHAT_PREFS_KEY, DEFAULT_CHAT, insideProject, loadChatPrefs, mentionOf, saveChatPrefs } from './chatPrefs';

describe('chat preferences', () => {
  beforeEach(() => localStorage.clear());

  it('defaults when nothing or garbage is saved', () => {
    expect(loadChatPrefs()).toEqual(DEFAULT_CHAT);
    localStorage.setItem(CHAT_PREFS_KEY, '{not json');
    expect(loadChatPrefs()).toEqual(DEFAULT_CHAT);
    localStorage.setItem(CHAT_PREFS_KEY, JSON.stringify({ agent: 'other', project: 3, models: { claude: 7 } }));
    expect(loadChatPrefs()).toEqual(DEFAULT_CHAT);
  });

  it('round-trips, with one model per agent', () => {
    const p = { project: 'C:\\p', account: 'c1', agent: 'codex' as const, models: { claude: '', codex: 'gpt-6', gemini: '' } };
    saveChatPrefs(p);
    expect(loadChatPrefs()).toEqual(p);
  });

  it('a mention is an @ that starts the question, until a space', () => {
    expect(mentionOf('@')).toBe('');
    expect(mentionOf('@Gam')).toBe('gam');
    for (const no of ['', 'hi @gam', '@gam what', 'a@b.c']) expect(mentionOf(no)).toBeNull();
  });

  it('shortens the paths of the project', () => {
    expect(insideProject('C:\\p\\app\\src\\a.ts', 'C:\\p\\app')).toBe('src\\a.ts');
    expect(insideProject('c:\\P\\app\\a.ts', 'C:\\p\\app\\team.code-workspace')).toBe('a.ts');
    expect(insideProject('C:\\p\\app2\\a.ts', 'C:\\p\\app')).toBe('C:\\p\\app2\\a.ts');
    expect(insideProject('main', '')).toBe('main');
  });
});
