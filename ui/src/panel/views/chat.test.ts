import { beforeEach, expect, it, vi } from 'vitest';

import type { ChatView, SpeechOption, SpeechView } from '../../lib/api';
import { autoHtml, autoOf, placesHtml, speechHtml } from './chat';

vi.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => undefined) }));

const option = (id: string, best = false): SpeechOption => ({ id, best, gpu: false, download_mb: 1500, minutes: 2, measured: false });
const speech = (v: Partial<SpeechView> = {}): SpeechView => ({
  using: '',
  installing: '',
  error: '',
  machine: { cpu: 'CPU', threads: 8, ram_gb: 16, gpu: '', vram_gb: 0, driver: 0, free_gb: 90 },
  options: [option('best'), option('light', true)],
  ...v,
});
const installs = () => [...document.querySelectorAll<HTMLButtonElement>('[data-cs-install]')];

beforeEach(() => (document.body.innerHTML = ''));

it('what suits the computer goes first and is marked', () => {
  document.body.innerHTML = speechHtml(speech(), 0);
  expect(installs().map((b) => b.dataset.csInstall)).toEqual(['light', 'best']);
  expect(document.querySelector('li')?.textContent).toContain('Recommended');
  expect(document.querySelector('li')?.textContent).toContain('1.5 GB');
});

it('while something is installed nothing else can be', () => {
  document.body.innerHTML = speechHtml(speech({ installing: 'Downloading…', using: 'best' }), 1);
  expect(installs().every((b) => b.disabled)).toBe(true);
  expect(document.querySelector('[data-cs-cancel]')).not.toBeNull();
  expect(document.querySelector<HTMLButtonElement>('[data-cs-remove]')?.disabled).toBe(true);
});

it('says so when the computer cannot do it', () => {
  document.body.innerHTML = speechHtml(speech({ options: [] }), 0);
  expect(installs()).toHaveLength(0);
  expect(document.querySelector('.warn')).not.toBeNull();
});

it('the folder in use is shown even if it was not found alone', () => {
  const v = {
    place: { path: 'D:\\<b>mine', name: '<b>mine', obsidian: false },
    found: [{ path: 'C:\\vault', name: 'vault', obsidian: true }],
  };
  document.body.innerHTML = placesHtml(v as unknown as ChatView);
  const cards = [...document.querySelectorAll<HTMLElement>('[data-cs-place]')];
  expect(cards.map((c) => [c.dataset.csPlace, c.classList.contains('on')])).toEqual([
    ['D:\\<b>mine', true],
    ['C:\\vault', false],
  ]);
  expect(cards[1]?.textContent).toContain('Obsidian');
});

it('the summaries are off until they are planned, and show when they come', () => {
  const show = (agenda: unknown[]) => (document.body.innerHTML = autoHtml({ agenda } as unknown as ChatView));
  show([]);
  const on = () => [...document.querySelectorAll<HTMLInputElement>('[data-ca-on]')].map((b) => [b.dataset.caOn, b.checked]);
  expect(on()).toEqual([
    ['morning', false],
    ['report', false],
  ]);
  expect(document.querySelector('[data-ca-time]')).toBeNull();
  const morning = { id: 1, kind: 'morning', text: '', at: '2026-12-24T07:15', every: 'week', days: [2, 4], day: 0, area: null };
  show([morning]);
  expect(on()[0]).toEqual(['morning', true]);
  expect(document.querySelector<HTMLInputElement>('[data-ca-time="morning"]')?.value).toBe('07:15');
  expect(document.querySelector('[data-ca-days="morning"]')?.textContent).toContain('Tuesday, Thursday');
  // Every day, as it is said in the chat.
  expect(autoOf({ agenda: [{ ...morning, every: 'day', days: [] }] } as unknown as ChatView, 'morning').days).toBe('1,2,3,4,5,6,7');
});
