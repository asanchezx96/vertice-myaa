// The Agents view's data: what the backend sent so far (see src-tauri/src/agents.rs) and the
// graph drawn from it. Nothing here touches the page, so it can be tested on its own.
import type { AgentEvent, AgentSession, AgentsDelta } from './api';

/** The node that stands for the person giving Claude Code its instructions. */
export const YOU = 'you';
/** As many events as the backend keeps. */
export const MAX_EVENTS = 3000;
/** The last events of every session stay, however old (as in the backend). */
export const KEEP_PER_SESSION = 12;

export interface Store {
  epoch: number;
  cursor: number;
  sessions: Map<string, AgentSession>;
  events: Map<string, AgentEvent>;
  /** Events of each session, oldest first. */
  bySession: Map<string, AgentEvent[]>;
  /** How many old events of a session were dropped (its dots keep their place). */
  dropped: Map<string, number>;
}

export const newStore = (): Store => ({
  epoch: 0,
  cursor: 0,
  sessions: new Map(),
  events: new Map(),
  bySession: new Map(),
  dropped: new Map(),
});

const byTime = (a: AgentEvent, b: AgentEvent) => a.ts - b.ts || a.seq - b.seq;

/** Adds what changed to the store. Returns the events that were not there before. */
export function applyDelta(st: Store, d: AgentsDelta): { reset: boolean; fresh: AgentEvent[] } {
  const reset = d.reset || d.epoch !== st.epoch;
  if (reset) {
    st.sessions.clear();
    st.events.clear();
    st.bySession.clear();
    st.dropped.clear();
  }
  st.epoch = d.epoch;
  st.cursor = d.cursor;
  for (const s of d.sessions) st.sessions.set(s.key, s);
  const fresh: AgentEvent[] = [];
  const unsorted = new Set<string>();
  for (const ev of d.events) {
    let list = st.bySession.get(ev.sid);
    if (!list) st.bySession.set(ev.sid, (list = []));
    if (st.events.has(ev.id)) {
      const i = list.findIndex((x) => x.id === ev.id);
      if (i >= 0) list[i] = ev;
    } else {
      const last = list.at(-1);
      if (last && byTime(last, ev) > 0) unsorted.add(ev.sid);
      list.push(ev);
      fresh.push(ev);
    }
    st.events.set(ev.id, ev);
  }
  for (const sid of unsorted) st.bySession.get(sid)?.sort(byTime);
  if (st.events.size > MAX_EVENTS + 200) trim(st);
  return { reset, fresh };
}

/** Drops the oldest events beyond the limit, but never the last few of a session. */
function trim(st: Store): void {
  const all = [...st.events.values()].sort(byTime);
  const seen = new Map<string, number>();
  const kept = new Set<string>();
  for (const e of all.toReversed()) {
    const n = (seen.get(e.sid) ?? 0) + 1;
    seen.set(e.sid, n);
    if (n <= KEEP_PER_SESSION) kept.add(e.id);
  }
  const old = all.filter((e) => !kept.has(e.id)).slice(0, all.length - MAX_EVENTS);
  const gone = new Set(old.map((e) => e.id));
  for (const e of old) {
    st.events.delete(e.id);
    st.dropped.set(e.sid, (st.dropped.get(e.sid) ?? 0) + 1);
  }
  for (const sid of new Set(old.map((e) => e.sid))) {
    st.bySession.set(sid, st.bySession.get(sid)?.filter((e) => !gone.has(e.id)) ?? []);
  }
}

/** Written to in the last seconds and not marked as finished. */
export const isLive = (s: AgentSession, now: number = Date.now()): boolean => !s.done && now - s.last < 20_000;

/** The session that launched this one: its tool's own parent, or the Claude Code session. */
export const sourceOf = (s: AgentSession): string => s.parent || s.from;

/** A conversation of yours with Claude Code (not a sub-agent Claude Code launched). */
export const isTop = (s: AgentSession): boolean => s.agent === 'claude' && !s.parent;

/**
 * The conversation a session belongs to: the Claude Code session at the top of the chain
 * of who launched whom (its own key when nothing launched it).
 */
export function rootOf(sessions: ReadonlyMap<string, AgentSession>, s: AgentSession): string {
  let top = s;
  for (let i = 0; i < 8 && !isTop(top); i++) {
    const up = sessions.get(sourceOf(top));
    if (!up) break;
    top = up;
  }
  return top.key;
}

export interface Conversation {
  session: AgentSession;
  /** Sessions it launched (sub-agents and other tools), directly or through them. */
  agents: number;
  last: number;
}

/** The Claude Code conversations of a project (all of them with ALL), the most recently active first. */
export function conversationsOf(sessions: ReadonlyMap<string, AgentSession>, project: string): Conversation[] {
  const map = new Map<string, Conversation>();
  for (const s of sessions.values()) {
    if (isTop(s) && (project === ALL || s.project === project)) map.set(s.key, { session: s, agents: 0, last: s.last });
  }
  for (const s of sessions.values()) {
    const c = isTop(s) ? undefined : map.get(rootOf(sessions, s));
    if (!c) continue;
    c.agents++;
    c.last = Math.max(c.last, s.last);
  }
  return [...map.values()].sort((a, b) => b.last - a.last);
}

export interface Link {
  a: string;
  b: string;
  /** you → Claude Code, a task handed to another tool, or a sub-agent of the same tool. */
  kind: 'you' | 'job' | 'sub';
  /** Deduced from the folder and the time, not seen in a command. */
  weak: boolean;
}

/** The lines between the sessions in `shown`. */
export function linksOf(sessions: Iterable<AgentSession>, shown: ReadonlySet<string>): Link[] {
  const links: Link[] = [];
  for (const s of sessions) {
    if (!shown.has(s.key)) continue;
    if (s.parent && shown.has(s.parent)) links.push({ a: s.parent, b: s.key, kind: 'sub', weak: false });
    else if (s.agent === 'claude') links.push({ a: YOU, b: s.key, kind: 'you', weak: false });
    else if (s.from && shown.has(s.from)) links.push({ a: s.from, b: s.key, kind: 'job', weak: s.weak });
  }
  return links;
}

export interface ProjectCount {
  path: string;
  sessions: number;
  /** Sessions launched by another (Codex, Antigravity, sub-agents): where there is something to see between agents. */
  others: number;
  last: number;
}

/** The projects with sessions, the most recently active first. */
export function projectsOf(sessions: Iterable<AgentSession>): ProjectCount[] {
  const map = new Map<string, ProjectCount>();
  for (const s of sessions) {
    let p = map.get(s.project);
    if (!p) map.set(s.project, (p = { path: s.project, sessions: 0, others: 0, last: 0 }));
    p.sessions++;
    if (!isTop(s)) p.others++;
    p.last = Math.max(p.last, s.last);
  }
  return [...map.values()].sort((a, b) => b.last - a.last);
}

/** The choice that shows every project. */
export const ALL = '*';

/**
 * The project to show: the saved one while it has sessions; otherwise the one where agents
 * are working together, or all of them when there is none.
 */
export function pickProject(list: ProjectCount[], saved: string | null): string {
  if (saved !== null && (saved === ALL || list.some((p) => p.path === saved))) return saved;
  const best = [...list].sort((a, b) => b.others - a.others)[0];
  return best?.others ? best.path : ALL;
}

/** Where the i-th dot of a node goes: a sunflower spiral, the newest outside. */
export function dotAt(i: number, turn: number, r: number, step: number): [number, number] {
  const ang = turn * 2.399963;
  const rad = r + 8 + step * Math.sqrt(i + 0.6);
  return [Math.cos(ang) * rad, Math.sin(ang) * rad];
}

/** "C:\work\game\art" → "game/art". */
export const shortDir = (path: string): string => path.split(/[\\/]/).filter(Boolean).slice(-2).join('/');

/** One line of at most `n` characters. */
export function clip(s: string, n: number): string {
  const flat = s.replace(/\s+/g, ' ').trim();
  return flat.length > n ? `${flat.slice(0, n - 1)}…` : flat;
}
