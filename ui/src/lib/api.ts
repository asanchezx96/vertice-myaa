// The pages' view of the Rust backend: the generated commands and events (bindings.ts),
// plus a few conveniences on top.
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { commands, events, type AppState, type FolderReply, type View } from '../bindings';

export { commands, events };
export type * from '../bindings';

export const errorText = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/** What a change to the accounts or folders gives back: never throws. */
export type FolderResult<T> = { ok: true; result: T; state: View } | { ok: false; error: string; state: View | null };

/**
 * Runs a command that changes the accounts or folders. A failure becomes { ok: false, error }
 * with the folder list re-read, so the page can always repaint what is there.
 */
export async function folderCall<T>(call: Promise<FolderReply<T>>): Promise<FolderResult<T>> {
  try {
    const r = await call;
    return { ok: true, result: r.result, state: r.state };
  } catch (e) {
    return { ok: false, error: errorText(e), state: await commands.foldersGet().catch(() => null) };
  }
}

/** Sign-in problems of the account that would open `path` (none if it cannot tell). */
export const foldersCheck = (path: string): Promise<string[]> => commands.foldersCheck(path).catch(() => []);

export const startDrag = (): Promise<void> => getCurrentWindow().startDragging();

/** Files dragged from the Explorer: `over` while they are above the window, `drop` with their paths. */
export const onFiles = (over: (on: boolean) => void, drop: (paths: string[]) => void) =>
  getCurrentWebview().onDragDropEvent(({ payload: p }) => {
    over(p.type === 'enter' || p.type === 'over');
    if (p.type === 'drop' && p.paths.length) drop(p.paths);
  });

/** Calls `cb` with every new state the backend pushes. */
export const onState = (cb: (s: AppState) => void) => events.state.listen((e) => cb(e.payload));
