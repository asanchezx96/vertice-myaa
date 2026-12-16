import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, expect, it } from 'vitest';
import { commands, folderCall } from './api';

const view = { profiles: [], entries: [], plans: {} };
afterEach(() => clearMocks());

it('passes the result and the new folder list through', async () => {
  mockIPC((cmd) => (cmd === 'folders_add' ? { result: 2, state: view } : null));
  await expect(folderCall(commands.foldersAdd(['C:\\a'], ''))).resolves.toEqual({ ok: true, result: 2, state: view });
});

it('turns a failure into a message and re-reads the folder list', async () => {
  mockIPC((cmd) => {
    if (cmd === 'folders_add') throw new Error('That folder does not exist');
    if (cmd === 'folders_get') return view;
    return null;
  });
  await expect(folderCall(commands.foldersAdd(['C:\\a'], ''))).resolves.toEqual({
    ok: false,
    error: 'That folder does not exist',
    state: view,
  });
});
