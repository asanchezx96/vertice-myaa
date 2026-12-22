import { beforeEach, expect, it, vi } from 'vitest';

import type { ChatView, SpeechOption, SpeechView } from '../../lib/api';
import { placesHtml, speechHtml } from './chat';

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
