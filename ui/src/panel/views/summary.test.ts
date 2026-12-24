import { beforeEach, expect, it, vi } from 'vitest';

import type { Account, AppState, DiagItem, View } from '../../lib/api';
import { data } from '../state';
import { renderStart } from './summary';

vi.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => undefined) }));

const program = (name: string, level: DiagItem['level'], action = ''): DiagItem => ({
  level,
  name,
  detail: '',
  fix: `About ${name}`,
  action,
});
const account = (signedIn: boolean) => ({ claude: { own: true, signedIn }, codex: { own: true, signedIn: false } }) as unknown as Account;
const steps = () =>
  [...document.querySelectorAll('.start-chip')].map((x) =>
    x.classList.contains('done') ? 'done' : x.classList.contains('next') ? 'next' : '',
  );

beforeEach(() => {
  localStorage.clear();
  document.body.innerHTML = '<div id="start"></div>';
  data.S = { accounts: [account(false)] } as unknown as AppState;
  data.F = { entries: [] } as unknown as View;
  data.P = [];
});

it('a new computer starts by installing what is missing', () => {
  data.P = [program('VS Code', 'error', 'get-vscode'), program('Claude Code', 'error', 'get-claude'), program('Git', 'ok')];
  renderStart();
  expect(steps()).toEqual(['next', '', '', '']);
  expect([...document.querySelectorAll<HTMLElement>('[data-fix]')].map((b) => b.dataset.fix)).toEqual(['get-vscode', 'get-claude']);
  expect(document.querySelector('.start-programs')?.textContent).not.toContain('Git');
  expect(document.querySelector('[data-programs-check]')).not.toBeNull();
});

it('then an account and a project', () => {
  renderStart();
  expect(steps()).toEqual(['done', 'next', '', '']);
  expect(document.querySelector<HTMLElement>('[data-view]')?.dataset.view).toBe('accounts');

  data.S = { accounts: [account(true)] } as unknown as AppState;
  renderStart();
  expect(steps()).toEqual(['done', 'done', 'next', '']);
  expect(document.querySelector<HTMLElement>('[data-view]')?.dataset.view).toBe('folders');
});

it('does not show before the programs are known, nor once hidden', () => {
  data.P = null;
  renderStart();
  expect(document.querySelector('#start')?.innerHTML).toBe('');

  data.P = [];
  localStorage.setItem('startHidden', '1');
  renderStart();
  expect(document.querySelector('#start')?.innerHTML).toBe('');
});
