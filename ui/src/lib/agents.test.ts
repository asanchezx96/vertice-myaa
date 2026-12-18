import { describe, expect, it } from 'vitest';
import type { AgentEvent, AgentSession, AgentsDelta } from './api';
import {
  ALL,
  KEEP_PER_SESSION,
  MAX_EVENTS,
  YOU,
  applyDelta,
  conversationsOf,
  rootOf,
  clip,
  dotAt,
  isLive,
  linksOf,
  newStore,
  pickProject,
  projectsOf,
  shortDir,
} from './agents';

const session = (key: string, over: Partial<AgentSession> = {}): AgentSession => ({
  key,
  agent: key.startsWith('claude') ? 'claude' : key.startsWith('codex') ? 'codex' : 'gemini',
  n: 1,
  rev: 1,
  ide: false,
  title: '',
  cwd: '',
  model: '',
  tokens: 0,
  last: 0,
  done: false,
  parent: '',
  from: '',
  weak: false,
  ask: null,
  reply: null,
  project: '',
  ...over,
});

const event = (id: string, sid: string, ts: number, over: Partial<AgentEvent> = {}): AgentEvent => ({
  id,
  seq: ts,
  rev: ts,
  ts,
  agent: 'claude',
  sid,
  kind: 'say',
  label: '',
  text: id,
  out: '',
  err: false,
  meta: '',
  to: null,
  images: [],
  ...over,
});

const delta = (over: Partial<AgentsDelta>): AgentsDelta => ({ epoch: 1, cursor: 1, reset: false, sessions: [], events: [], ...over });

describe('applyDelta', () => {
  it('adds new events in order and replaces the ones that changed', () => {
    const st = newStore();
    const first = applyDelta(
      st,
      delta({ reset: true, sessions: [session('claude:a')], events: [event('e2', 'claude:a', 2), event('e1', 'claude:a', 1)] }),
    );
    expect(first.reset).toBe(true);
    expect(st.bySession.get('claude:a')?.map((e) => e.id)).toEqual(['e1', 'e2']);

    const next = applyDelta(st, delta({ cursor: 5, events: [event('e1', 'claude:a', 1, { out: 'done' }), event('e3', 'claude:a', 3)] }));
    expect(next.reset).toBe(false);
    expect(next.fresh.map((e) => e.id)).toEqual(['e3']);
    expect(st.bySession.get('claude:a')?.map((e) => e.out)).toEqual(['done', '', '']);
    expect(st.cursor).toBe(5);
  });

  it('starts over when the backend has a new watcher', () => {
    const st = newStore();
    applyDelta(st, delta({ sessions: [session('claude:a')], events: [event('e1', 'claude:a', 1)] }));
    const again = applyDelta(st, delta({ epoch: 2, sessions: [session('codex:b')] }));
    expect(again.reset).toBe(true);
    expect([...st.sessions.keys()]).toEqual(['codex:b']);
    expect(st.events.size).toBe(0);
  });

  it('keeps only the newest events', () => {
    const st = newStore();
    const many = Array.from({ length: MAX_EVENTS + 201 }, (_, i) => event(`e${i}`, i % 2 ? 'claude:a' : 'codex:b', i));
    applyDelta(st, delta({ events: many }));
    expect(st.events.size).toBe(MAX_EVENTS);
    expect(st.events.has('e0')).toBe(false);
    expect(st.bySession.get('claude:a')?.[0]?.id).toBe('e201');
    expect((st.dropped.get('claude:a') ?? 0) + (st.dropped.get('codex:b') ?? 0)).toBe(201);
  });

  it('keeps the last events of an old session', () => {
    const st = newStore();
    const old = Array.from({ length: 20 }, (_, i) => event(`o${i}`, 'codex:old', i));
    const busy = Array.from({ length: MAX_EVENTS + 300 }, (_, i) => event(`b${i}`, 'claude:a', 1000 + i));
    applyDelta(st, delta({ events: [...old, ...busy] }));
    expect(st.bySession.get('codex:old')?.map((e) => e.id)).toEqual(Array.from({ length: KEEP_PER_SESSION }, (_, i) => `o${i + 8}`));
    expect(st.events.size).toBe(MAX_EVENTS);
    expect(st.dropped.get('codex:old')).toBe(8);
  });
});

describe('graph', () => {
  const sessions = [
    session('claude:a', { project: 'C:\\game', last: 50 }),
    session('codex:b', { from: 'claude:a', project: 'C:\\game', last: 40 }),
    session('gemini:c', { from: 'claude:a', weak: true, project: 'C:\\game', last: 30 }),
    session('gemini:d', { parent: 'gemini:c', from: 'claude:a', project: 'C:\\game', last: 20 }),
    session('claude:z', { project: 'C:\\web', last: 90 }),
  ];

  it('links you, tasks and sub-agents among the sessions shown', () => {
    const shown = new Set(['claude:a', 'codex:b', 'gemini:c', 'gemini:d']);
    expect(linksOf(sessions, shown)).toEqual([
      { a: YOU, b: 'claude:a', kind: 'you', weak: false },
      { a: 'claude:a', b: 'codex:b', kind: 'job', weak: false },
      { a: 'claude:a', b: 'gemini:c', kind: 'job', weak: true },
      { a: 'gemini:c', b: 'gemini:d', kind: 'sub', weak: false },
    ]);
    // With its parent hidden, a sub-agent hangs from the Claude Code session.
    expect(linksOf(sessions, new Set(['claude:a', 'gemini:d']))[1]).toEqual({ a: 'claude:a', b: 'gemini:d', kind: 'job', weak: false });
  });

  it('treats a Claude Code sub-agent as part of the conversation that launched it', () => {
    const all = [...sessions, session('claude:a/agent-x', { parent: 'claude:a', project: 'C:\\game', last: 60 })];
    const map = new Map(all.map((s) => [s.key, s]));
    const sub = all.at(-1) as AgentSession;
    expect(rootOf(map, sub)).toBe('claude:a');
    expect(conversationsOf(map, 'C:\\game').map((c) => [c.session.key, c.agents, c.last])).toEqual([['claude:a', 4, 60]]);
    expect(linksOf(all, new Set(['claude:a', 'claude:a/agent-x']))).toEqual([
      { a: YOU, b: 'claude:a', kind: 'you', weak: false },
      { a: 'claude:a', b: 'claude:a/agent-x', kind: 'sub', weak: false },
    ]);
  });

  it('counts sessions by project and picks the one with agents working together', () => {
    const list = projectsOf(sessions);
    expect(list.map((p) => [p.path, p.sessions, p.others])).toEqual([
      ['C:\\web', 1, 0],
      ['C:\\game', 4, 3],
    ]);
    expect(pickProject(list, null)).toBe('C:\\game');
    expect(pickProject(list, 'C:\\web')).toBe('C:\\web');
    expect(pickProject(list, ALL)).toBe(ALL);
    expect(pickProject(list, 'C:\\gone')).toBe('C:\\game');
    expect(pickProject(projectsOf([sessions[4] as AgentSession]), null)).toBe(ALL);
  });

  it('groups sessions by the Claude Code conversation that launched them', () => {
    const map = new Map(sessions.map((s) => [s.key, s]));
    expect(sessions.map((s) => rootOf(map, s))).toEqual(['claude:a', 'claude:a', 'claude:a', 'claude:a', 'claude:z']);
    expect(rootOf(map, session('codex:solo'))).toBe('codex:solo');
    expect(conversationsOf(map, 'C:\\game').map((c) => [c.session.key, c.agents, c.last])).toEqual([['claude:a', 3, 50]]);
    expect(conversationsOf(map, ALL).map((c) => c.session.key)).toEqual(['claude:z', 'claude:a']);
  });

  it('tells what is live', () => {
    expect(isLive(session('codex:b', { last: 1000 }), 5000)).toBe(true);
    expect(isLive(session('codex:b', { last: 1000, done: true }), 5000)).toBe(false);
    expect(isLive(session('codex:b', { last: 1000 }), 60_000)).toBe(false);
  });
});

describe('helpers', () => {
  it('places dots further out as they are newer', () => {
    const [x0, y0] = dotAt(0, 0, 10, 4);
    const [x9, y9] = dotAt(9, 9, 10, 4);
    expect(Math.hypot(x9, y9)).toBeGreaterThan(Math.hypot(x0, y0));
    expect(Math.hypot(x0, y0)).toBeGreaterThan(18);
  });

  it('shortens folders and texts', () => {
    expect(shortDir('C:\\work\\game\\art')).toBe('game/art');
    expect(shortDir('')).toBe('');
    expect(clip('  a\n b   c ', 20)).toBe('a b c');
    expect(clip('abcdef', 4)).toBe('abc…');
  });
});
