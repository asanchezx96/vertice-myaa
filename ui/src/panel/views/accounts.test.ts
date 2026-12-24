import { beforeEach, expect, it, vi } from 'vitest';

import type { Account, AppState, SignIn, ToolView } from '../../lib/api';
import { data } from '../state';
import { perUse } from './accounts';

vi.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => undefined) }));

const claude = (signIn: SignIn, planUnused = false): ToolView => ({
  own: true,
  signedIn: true,
  signIn,
  planUnused,
  email: '',
  plan: planUnused ? 'Max' : '',
  windows: [],
});
const account = (info: ToolView): Account => ({ id: 'a1', name: 'Work', normal: false, claude: info, codex: info });
const show = (info: ToolView) => (document.body.innerHTML = perUse(account(info), 'claude'));
const windowsKey = (name: string | null) => (data.S = { windowsKey: name } as unknown as AppState);

beforeEach(() => windowsKey(null));

it('a key of the account has no warning and can be changed in its file', () => {
  show(claude('key'));
  expect(document.querySelector('.warn-box')).toBeNull();
  expect(document.querySelector<HTMLElement>('[data-a-key-file]')?.dataset.aKeyFile).toBe('a1');
});

it('warns when a Windows key is charged instead of the plan', () => {
  windowsKey('ANTHROPIC_API_KEY');
  show(claude('key', true));
  expect(document.querySelector('.warn-box')?.textContent).toContain('Max plan');
  expect(document.querySelector('.warn-box code')?.textContent).toBe('ANTHROPIC_API_KEY');
  expect(document.querySelector('[data-fix="windows-vars"]')).not.toBeNull();
  expect(document.querySelector('[data-a-key-file]')).toBeNull();
});

it('says where the key is when it comes from Windows, without a warning if there is no plan', () => {
  windowsKey('ANTHROPIC_AUTH_TOKEN');
  show(claude('key'));
  expect(document.querySelector('.warn-box')).toBeNull();
  expect(document.querySelector('.tb-limits code')?.textContent).toBe('ANTHROPIC_AUTH_TOKEN');
  expect(document.querySelector('[data-fix="windows-vars"]')).not.toBeNull();
});

it('does not speak of a key when it is a cloud provider that is used', () => {
  windowsKey('ANTHROPIC_API_KEY');
  show(claude('cloud', true));
  expect(document.querySelector('.warn-box')?.textContent).toContain('cloud provider');
  expect(document.body.textContent).not.toContain('API key');
  expect(document.querySelector('[data-fix], [data-a-key-file]')).toBeNull();
});
