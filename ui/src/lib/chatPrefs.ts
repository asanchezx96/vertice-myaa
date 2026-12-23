// Who answers in the chat (agent, account and model), about what and how far it can go. Kept in
// localStorage, which every window shares: it can be changed in the chat and in Settings › Chat,
// and each one follows the other.
import type { ChatAgent, ChatArea, ChatBy, ChatMode, EntryView, View } from '../bindings';
import { categoryIn } from './categories';

export const AGENTS = ['claude', 'codex', 'gemini'] as const satisfies readonly ChatAgent[];
export const AGENT_NAMES: Record<ChatAgent, string> = { claude: 'Claude Code', codex: 'Codex', gemini: 'Gemini' };

/** From the one that does least to the one that does most. */
export const MODES = ['read', 'ask', 'edits', 'auto'] as const satisfies readonly ChatMode[];

export interface ChatPrefs {
  /** Account that answers ('' = the normal one). */
  account: string;
  agent: ChatAgent;
  /** Model per agent; '' = the tool's own default. */
  models: Record<ChatAgent, string>;
  /** The company or group everything is about; '' = all of them. */
  area: string;
  /** What the agent can do without asking. */
  mode: ChatMode;
}

export const CHAT_PREFS_KEY = 'vertice:chat';
export const CHAT_ABOUT_KEY = 'vertice:chat-about';

/** Sonnet: quick, and it spends less of the plan's limits than the default model. */
export const DEFAULT_CHAT: ChatPrefs = {
  account: '',
  agent: 'claude',
  models: { claude: 'sonnet', codex: '', gemini: '' },
  area: '',
  mode: 'ask',
};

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
    account: typeof v.account === 'string' ? v.account : d.account,
    agent: AGENTS.find((a) => a === v.agent) ?? d.agent,
    models: { claude: model('claude'), codex: model('codex'), gemini: model('gemini') },
    area: typeof v.area === 'string' ? v.area : d.area,
    mode: MODES.find((m) => m === v.mode) ?? d.mode,
  };
}

export function saveChatPrefs(p: ChatPrefs): void {
  localStorage.setItem(CHAT_PREFS_KEY, JSON.stringify(p));
}

/** Who answers, as the backend takes it: with the normal account if the agent is not used with the chosen one. */
export const chatBy = (P: ChatPrefs, folders: Pick<View, 'profiles'> | null, area: ChatArea | null): ChatBy => ({
  agent: P.agent,
  account: P.agent !== 'gemini' && folders?.profiles.find((p) => p.id === P.account)?.[P.agent] ? P.account : '',
  model: P.models[P.agent],
  area,
  mode: P.mode,
});

/** The groups of the projects with what is in each one, for what the backend tells by group. */
export const groupsOf = (groups: string[], projCats: Record<string, string>, entries: EntryView[]): ChatArea[] =>
  groups.flatMap((g) => areaNamed(g, groups, projCats, entries) ?? []).filter((g) => g.projects.length);

const sameName = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: 'base' }) === 0;

/** What the chat can be limited to: the groups of the projects and the main folders of the notes. */
export const areasOf = (groups: string[], folders: string[]): string[] => [
  ...groups,
  ...folders.filter((f) => !groups.some((g) => sameName(f, g))),
];

/** The area called `name` with its projects, or null if there is none. */
export function areaNamed(name: string, areas: string[], projCats: Record<string, string>, entries: EntryView[]): ChatArea | null {
  const area = areas.find((a) => sameName(a, name));
  if (!name || !area) return null;
  return { name: area, projects: entries.map((e) => e.path).filter((p) => sameName(categoryIn(areas, projCats, p), area)) };
}

/** The widget leaves here the project the chat is opened about, by its name. */
export const askAbout = (name: string): void => localStorage.setItem(CHAT_ABOUT_KEY, name);
export function takeAbout(): string {
  const name = localStorage.getItem(CHAT_ABOUT_KEY) ?? '';
  localStorage.removeItem(CHAT_ABOUT_KEY);
  return name;
}

/** "@gam" right before the caret looks for a project: where the @ is and what follows it. */
export function mentionOf(text: string, caret: number): { from: number; word: string } | null {
  const word = /(?:^|\s)@([^\s@]*)$/.exec(text.slice(0, caret))?.[1];
  return word === undefined ? null : { from: caret - word.length - 1, word: word.toLowerCase() };
}

/** A path from the folder of its project on; any other stays as it is. */
export function inProject(path: string, projects: string[]): string {
  const dirs = projects.map((p) => p.replace(/\\[^\\]+\.code-workspace$/i, '').replace(/\\+$/, ''));
  const dir = dirs.filter((d) => d && `${path.toLowerCase()}\\`.startsWith(`${d.toLowerCase()}\\`)).sort((a, b) => b.length - a.length)[0];
  return dir ? path.slice(dir.lastIndexOf('\\') + 1) : path;
}
