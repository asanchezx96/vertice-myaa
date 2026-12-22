// What the chat window has chosen: project, agent and model. Kept in localStorage, which every
// window shares: the widget writes the project to open the chat on it, and an open chat follows.
import type { ChatAgent } from '../bindings';

export const AGENTS = ['claude', 'codex', 'gemini'] as const satisfies readonly ChatAgent[];

export interface ChatPrefs {
  /** Path of the project; '' = none. */
  project: string;
  /** Account that answers when there is no project ('' = the normal one). */
  account: string;
  agent: ChatAgent;
  /** Model per agent; '' = the tool's own default. */
  models: Record<ChatAgent, string>;
}

export const CHAT_PREFS_KEY = 'vertice:chat';

/** Sonnet: quick, and it spends less of the plan's limits than the default model. */
export const DEFAULT_CHAT: ChatPrefs = { project: '', account: '', agent: 'claude', models: { claude: 'sonnet', codex: '', gemini: '' } };

export function loadChatPrefs(): ChatPrefs {
  let v: Partial<Record<keyof ChatPrefs, unknown>> = {};
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(CHAT_PREFS_KEY) ?? '{}');
    if (raw && typeof raw === 'object' && !Array.isArray(raw)) v = raw;
  } catch {
    /* defaults */
  }
  const d = DEFAULT_CHAT;
  const saved = (v.models && typeof v.models === 'object' ? v.models : {}) as Record<string, unknown>;
  const model = (a: ChatAgent) => (typeof saved[a] === 'string' ? saved[a] : d.models[a]);
  return {
    project: typeof v.project === 'string' ? v.project : d.project,
    account: typeof v.account === 'string' ? v.account : d.account,
    agent: AGENTS.find((a) => a === v.agent) ?? d.agent,
    models: { claude: model('claude'), codex: model('codex'), gemini: model('gemini') },
  };
}

export function saveChatPrefs(p: ChatPrefs): void {
  localStorage.setItem(CHAT_PREFS_KEY, JSON.stringify(p));
}

/** "@gam" at the start of a question picks a project: what was typed after the @, or null. */
export const mentionOf = (text: string): string | null => /^@(\S*)$/.exec(text)?.[1]?.toLowerCase() ?? null;

/** A path inside the project, without the project's folder; any other stays as it is. */
export function insideProject(path: string, project: string): string {
  const dir = project.replace(/\\[^\\]+\.code-workspace$/i, '').replace(/\\+$/, '');
  return dir && path.toLowerCase().startsWith(`${dir.toLowerCase()}\\`) ? path.slice(dir.length + 1) : path;
}
