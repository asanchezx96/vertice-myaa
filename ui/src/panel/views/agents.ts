// Panel: Agents view. A live graph of the conversations of Claude Code, Codex and
// Antigravity: every circle is a conversation, the dots around it are what it said and did,
// and the lines are the tasks one gave another. Clicking shows what was asked and answered.
// The data comes from agents_poll (src-tauri/src/agents.rs), only while this view is open.
import {
  ALL,
  YOU,
  applyDelta,
  clip,
  conversationsOf,
  rootOf,
  dotAt,
  isLive,
  isTop,
  linksOf,
  newStore,
  pickProject,
  projectsOf,
  shortDir,
  sourceOf,
  type Link,
} from '../../lib/agents';
import { commands, errorText, type AgentEvent, type AgentSaid, type AgentSession, type AgentTool } from '../../lib/api';
import { cssVar, esc, fmt, rel } from '../../lib/format';
import { locale, t } from '../../lib/i18n';
import { pickerHtml, type PickEvent } from '../../lib/picker';
import { $, $$, dialog, ownerOf } from '../state';

const AGENT: Record<AgentTool, string> = { claude: 'Claude Code', codex: 'Codex', gemini: 'Antigravity' };
const HOURS = [1, 4, 12, 24];
const POLL_MS = 800;
const POLL_HIDDEN_MS = 5000;
const STEPS_SHOWN = 200;
const TAU = Math.PI * 2;

interface GNode {
  id: string;
  you: boolean;
  x: number;
  y: number;
  vx: number;
  vy: number;
  pin: boolean;
  /** When it last lit up (performance.now()). */
  fire: number;
  r: number;
  s: AgentSession | null;
}

interface Pulse {
  from: string;
  to: string;
  color: string;
  t0: number;
}

type Hit = { type: 'node'; n: GNode } | { type: 'dot'; n: GNode; ev: AgentEvent } | { type: 'link'; l: Link };

const store = newStore();
let hours = ((n) => (HOURS.includes(n) ? n : 4))(Number(localStorage.getItem('agents:hours')));
let project = ALL;
/** Key of the Claude Code conversation shown alone with what it launched, or ALL. */
let conversation = ALL;
let running = false;
let loaded = false;
let failure = '';
let pollTimer: ReturnType<typeof setTimeout> | undefined;
let frameId = 0;
let bound = false;
let barSig = '';
let convSig = '';

const G = {
  nodes: new Map<string, GNode>(),
  links: [] as Link[],
  linked: new Set<string>(),
  sig: '',
  k: 1,
  tx: 0,
  ty: 0,
  /** Heat of the layout: the nodes move while it is above 0. */
  alpha: 0,
  hover: null as Hit | null,
  sel: '',
  selEv: '',
  pulses: [] as Pulse[],
  /** The user moved or zoomed: stop fitting everything on screen. */
  touched: false,
  drag: null as GNode | null,
  W: 0,
  H: 0,
  dirty: true,
};
/** When each new event arrived, for the ring that marks it. */
const born = new Map<string, number>();
const COL = { bg: '', ink: '', mute: '', claude: '', codex: '', gemini: '', err: '', font: 'sans-serif' };

/** The detail panel: whose it is and the step cards it shows (event id → rev). */
const P = { id: '', cards: new Map<string, number>(), timer: undefined as ReturnType<typeof setTimeout> | undefined };
const openCards = new Set<string>();
const images = new Map<string, string>();
let imageWatch: IntersectionObserver | null = null;

// ---------------- texts ----------------

const colorOf = (agent: AgentTool | undefined): string => (agent ? COL[agent] : COL.mute);
const nameOf = (s: AgentSession | null | undefined): string => (s ? `${AGENT[s.agent]} #${s.n}` : t.agents.you);
const titleOf = (s: AgentSession): string => s.title || shortDir(s.cwd) || t.agents.untitled;
const clock = (ts: number): string => new Date(ts).toLocaleTimeString(locale(), { hour12: false });
const lineCount = (s: string): number => s.split('\n').length;

function stateOf(s: AgentSession, now: number = Date.now()): string {
  if (isLive(s, now)) return t.agents.working;
  return s.done ? t.agents.finished(rel(s.last, now)) : rel(s.last, now);
}

function projectName(path: string): string {
  return ownerOf(path)?.name ?? (shortDir(path) || t.agents.noProject);
}

const inProject = (s: AgentSession): boolean => project === ALL || s.project === project;
/** Part of what is on screen: the chosen project and, if one is chosen, the conversation. */
const inScope = (s: AgentSession): boolean => inProject(s) && (conversation === ALL || rootOf(store.sessions, s) === conversation);

// ---------------- the graph ----------------

const isSub = (n: GNode): boolean => !!n.s?.parent && G.nodes.has(n.s.parent);
const dotCap = (n: GNode): number => (isSub(n) ? 24 : 120);
const dotStep = (n: GNode): number => (isSub(n) ? 2.7 : 4.1);

/** Radius of a node with its dots. */
function clusterR(n: GNode): number {
  if (n.you) return n.r + 6;
  const count = Math.min(store.bySession.get(n.id)?.length ?? 0, dotCap(n));
  return n.r + 9 + dotStep(n) * Math.sqrt(count + 0.6);
}

/** Makes the nodes and lines match the sessions of the chosen project. */
function syncGraph(): void {
  const want = new Set<string>();
  for (const s of store.sessions.values()) if (inScope(s)) want.add(s.key);
  if (want.size) want.add(YOU);
  let changed = false;
  for (const id of [...G.nodes.keys()]) {
    if (want.has(id)) continue;
    G.nodes.delete(id);
    changed = true;
    if (G.sel === id) select('');
  }
  // Launchers first, so each new node starts next to the one it hangs from.
  const level = (id: string): number => {
    const s = store.sessions.get(id);
    return !s ? 0 : isTop(s) ? 1 : s.parent ? 3 : 2;
  };
  for (const id of [...want].sort((a, b) => level(a) - level(b))) {
    if (G.nodes.has(id)) continue;
    const s = store.sessions.get(id);
    const anchor = s ? (G.nodes.get(sourceOf(s)) ?? (s.agent === 'claude' ? G.nodes.get(YOU) : undefined)) : undefined;
    let x = 0;
    let y = 0;
    if (id !== YOU) {
      const outward = anchor && !anchor.you;
      const a = outward ? Math.atan2(anchor.y, anchor.x) + (Math.random() - 0.5) * 1.6 : Math.random() * TAU;
      const d = !anchor ? 520 : anchor.you ? 300 : s?.parent ? 120 : 240;
      x = (anchor?.x ?? 0) + Math.cos(a) * d;
      y = (anchor?.y ?? 0) + Math.sin(a) * d;
    }
    G.nodes.set(id, { id, you: id === YOU, x, y, vx: 0, vy: 0, pin: id === YOU, fire: 0, r: 10, s: null });
    changed = true;
  }
  G.links = linksOf(store.sessions.values(), want);
  const sig = G.links.map((l) => `${l.a}>${l.b}${l.weak ? '~' : ''}`).join('|');
  if (sig !== G.sig) {
    G.sig = sig;
    changed = true;
  }
  G.linked = new Set(G.links.flatMap((l) => [l.a, l.b]));
  for (const n of G.nodes.values()) {
    n.s = store.sessions.get(n.id) ?? null;
    n.r = n.you ? 15 : !n.s ? 10 : isSub(n) ? (n.s.agent === 'claude' ? 11 : 7) : n.s.agent === 'claude' ? 17 : 13;
  }
  if (changed) G.alpha = Math.max(G.alpha, 0.7);
  G.dirty = true;
  renderEmpty();
}

const LINK_LEN = { you: 120, job: 90, sub: 40 };

/** One step of the layout: nodes repel, lines pull, nothing overlaps. */
function tick(): void {
  const ns = [...G.nodes.values()];
  const a = G.alpha;
  const R = ns.map(clusterR);
  ns.forEach((p, i) => {
    for (let j = i + 1; j < ns.length; j++) {
      const q = ns[j];
      if (!q) continue;
      let dx = q.x - p.x;
      let dy = q.y - p.y;
      let d2 = dx * dx + dy * dy;
      if (d2 < 1) {
        dx = Math.random() - 0.5;
        dy = Math.random() - 0.5;
        d2 = 1;
      }
      const d = Math.sqrt(d2);
      const min = (R[i] ?? 0) + (R[j] ?? 0) + 16;
      const f = (16000 / d2) * a;
      const fx = (dx / d) * f;
      const fy = (dy / d) * f;
      p.vx -= fx;
      p.vy -= fy;
      q.vx += fx;
      q.vy += fy;
      if (d < min) {
        const push = (min - d) * 0.5;
        const pFixed = p.pin || p === G.drag;
        const qFixed = q.pin || q === G.drag;
        const wp = pFixed ? 0 : qFixed ? 1 : 0.5;
        const wq = qFixed ? 0 : pFixed ? 1 : 0.5;
        p.x -= (dx / d) * push * wp;
        p.y -= (dy / d) * push * wp;
        q.x += (dx / d) * push * wq;
        q.y += (dy / d) * push * wq;
      }
    }
  });
  for (const l of G.links) {
    const p = G.nodes.get(l.a);
    const q = G.nodes.get(l.b);
    if (!p || !q) continue;
    const dx = q.x - p.x;
    const dy = q.y - p.y;
    const d = Math.hypot(dx, dy) || 1;
    const f = (d - (LINK_LEN[l.kind] + clusterR(p) + clusterR(q))) * 0.05 * a;
    const fx = (dx / d) * f;
    const fy = (dy / d) * f;
    p.vx += fx;
    p.vy += fy;
    q.vx -= fx;
    q.vy -= fy;
  }
  for (const n of ns) {
    const gravity = G.linked.has(n.id) ? 0.003 : 0.02;
    n.vx -= n.x * gravity * a;
    n.vy -= n.y * gravity * a;
    if (n.pin || n === G.drag) {
      n.vx = n.vy = 0;
      continue;
    }
    n.vx *= 0.8;
    n.vy *= 0.8;
    n.x += Math.max(-30, Math.min(30, n.vx));
    n.y += Math.max(-30, Math.min(30, n.vy));
  }
  G.alpha *= 0.99;
  if (G.alpha < 0.01) G.alpha = 0;
}

const panelWidth = (): number => {
  const panel = $('#agPanel');
  return panel.hidden ? 0 : panel.offsetWidth;
};

/** Moves the view toward showing every node; true while it is still moving. */
function fit(instant: boolean): boolean {
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const n of G.nodes.values()) {
    const r = clusterR(n) + 34;
    x0 = Math.min(x0, n.x - r);
    x1 = Math.max(x1, n.x + r);
    y0 = Math.min(y0, n.y - r - 18);
    y1 = Math.max(y1, n.y + r);
  }
  if (!Number.isFinite(x0)) return false;
  const W = Math.max(200, G.W - panelWidth());
  const H = Math.max(200, G.H);
  const k = Math.max(0.12, Math.min(W / (x1 - x0), H / (y1 - y0), 1.5));
  const tx = W / 2 - ((x0 + x1) / 2) * k;
  const ty = H / 2 - ((y0 + y1) / 2) * k;
  const f = instant ? 1 : 0.14;
  const moving = Math.abs(k - G.k) > 0.0005 || Math.abs(tx - G.tx) > 0.3 || Math.abs(ty - G.ty) > 0.3;
  G.k += (k - G.k) * f;
  G.tx += (tx - G.tx) * f;
  G.ty += (ty - G.ty) * f;
  return moving;
}

function centerOn(id: string): void {
  const n = G.nodes.get(id);
  if (!n) return;
  G.touched = true;
  G.k = Math.max(G.k, 0.9);
  G.tx = (G.W - panelWidth()) / 2 - n.x * G.k;
  G.ty = G.H / 2 - n.y * G.k;
  G.dirty = true;
}

type Pt = { x: number; y: number };

/** Lines are gentle curves: the control point of the one from p to q. */
function ctrlPt(p: Pt, q: Pt, kind: Link['kind']): Pt {
  const c = kind === 'sub' ? 0.06 : 0.14;
  return { x: (p.x + q.x) / 2 - (q.y - p.y) * c, y: (p.y + q.y) / 2 + (q.x - p.x) * c };
}

function curvePt(p: Pt, c: Pt, q: Pt, u: number): Pt {
  const v = 1 - u;
  return { x: v * v * p.x + 2 * v * u * c.x + u * u * q.x, y: v * v * p.y + 2 * v * u * c.y + u * u * q.y };
}

/** Colour, opacity and radius of an event's dot. */
function dotStyle(ev: AgentEvent, agentCol: string): [string, number, number] {
  if (ev.err) return [COL.err, 1, 3];
  switch (ev.kind) {
    case 'user':
      return [COL.ink, 1, 3.6];
    case 'say':
      return [agentCol, 1, 3.3];
    case 'handoff':
      return [ev.to ? COL[ev.to] : agentCol, 1, 3.8];
    case 'image':
      return [agentCol, 0.9, 2.7];
    case 'tool':
      return [agentCol, 0.5, 2.2];
    case 'think':
      return [agentCol, 0.4, 2];
    default:
      return [COL.mute, 0.55, 1.8];
  }
}

/** Calls `fn` with each event a node shows as a dot and where it is. */
function eachDot(n: GNode, fn: (ev: AgentEvent, x: number, y: number) => void): void {
  const list = store.bySession.get(n.id);
  if (!list?.length) return;
  const start = Math.max(0, list.length - dotCap(n));
  const turn = store.dropped.get(n.id) ?? 0;
  const step = dotStep(n);
  for (let i = start; i < list.length; i++) {
    const ev = list[i];
    if (!ev) continue;
    const [dx, dy] = dotAt(i - start, turn + i, n.r, step);
    fn(ev, n.x + dx, n.y + dy);
  }
}

function draw(now: number): void {
  const stage = $('#agStage');
  const cv = $<HTMLCanvasElement>('#agCanvas');
  const ctx = cv.getContext('2d');
  const dpr = window.devicePixelRatio || 1;
  const W = stage.clientWidth;
  const H = stage.clientHeight;
  if (!ctx || !W || !H) return;
  if (cv.width !== Math.round(W * dpr) || cv.height !== Math.round(H * dpr)) {
    cv.width = Math.round(W * dpr);
    cv.height = Math.round(H * dpr);
  }
  G.W = W;
  G.H = H;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, W, H);
  ctx.translate(G.tx, G.ty);
  ctx.scale(G.k, G.k);
  const k = G.k;
  const thin = 1 / Math.sqrt(k);
  const wall = Date.now();
  const hover = G.hover;
  const hot = new Set<string>([G.sel]);
  if (hover?.type === 'link') hot.add(hover.l.a).add(hover.l.b);
  else if (hover) hot.add(hover.n.id);
  hot.delete('');

  // Lines
  ctx.lineCap = 'round';
  for (const l of G.links) {
    const p = G.nodes.get(l.a);
    const q = G.nodes.get(l.b);
    if (!p || !q) continue;
    const c = ctrlPt(p, q, l.kind);
    const lit = hot.has(l.b) || (hot.has(l.a) && l.kind !== 'you') || (hover?.type === 'link' && hover.l === l);
    ctx.strokeStyle = l.kind === 'you' ? COL.mute : colorOf(q.s?.agent);
    ctx.globalAlpha = lit ? 0.95 : l.kind === 'you' ? 0.3 : l.kind === 'sub' ? 0.35 : 0.6;
    ctx.lineWidth = (lit ? 2.6 : l.kind === 'job' ? 1.8 : 1.2) * thin;
    ctx.setLineDash(l.weak ? [6 / k, 6 / k] : []);
    ctx.beginPath();
    ctx.moveTo(p.x, p.y);
    ctx.quadraticCurveTo(c.x, c.y, q.x, q.y);
    ctx.stroke();
  }
  ctx.setLineDash([]);

  // A task or an answer travelling along its line
  G.pulses = G.pulses.filter((pu) => {
    const u = (now - pu.t0) / 1300;
    if (u >= 1) {
      const dst = G.nodes.get(pu.to);
      if (dst) dst.fire = now;
      return false;
    }
    const l = G.links.find((x) => (x.a === pu.from && x.b === pu.to) || (x.a === pu.to && x.b === pu.from));
    const p = l && G.nodes.get(l.a);
    const q = l && G.nodes.get(l.b);
    if (!p || !q) return true;
    const eased = u < 0.5 ? 2 * u * u : 1 - (-2 * u + 2) ** 2 / 2;
    const at = curvePt(p, ctrlPt(p, q, l.kind), q, l.a === pu.from ? eased : 1 - eased);
    ctx.globalAlpha = 1;
    ctx.fillStyle = pu.color;
    ctx.shadowColor = pu.color;
    ctx.shadowBlur = 16;
    ctx.beginPath();
    ctx.arc(at.x, at.y, 5 * thin, 0, TAU);
    ctx.fill();
    ctx.shadowBlur = 0;
    return true;
  });

  // Dots, grouped by style so each style is one path
  const buckets = new Map<string, { color: string; alpha: number; r: number; pts: number[] }>();
  const rings: { x: number; y: number; r: number; color: string; alpha: number }[] = [];
  for (const n of G.nodes.values()) {
    if (n.you) continue;
    const col = colorOf(n.s?.agent);
    const dim = G.sel && G.sel !== n.id && !hot.has(n.id) ? 0.55 : 1;
    eachDot(n, (ev, x, y) => {
      const [color, al, r] = dotStyle(ev, col);
      const alpha = al * dim;
      const key = `${color}|${alpha.toFixed(2)}|${r}`;
      let b = buckets.get(key);
      if (!b) buckets.set(key, (b = { color, alpha, r, pts: [] }));
      b.pts.push(x, y);
      const age = now - (born.get(ev.id) ?? -1e9);
      if (ev.id === G.selEv || (hover?.type === 'dot' && hover.ev.id === ev.id)) rings.push({ x, y, r: r + 3.5, color: COL.ink, alpha: 1 });
      else if (age < 1800) rings.push({ x, y, r: r + 2 + (age / 1800) * 9, color, alpha: 1 - age / 1800 });
    });
  }
  for (const b of buckets.values()) {
    ctx.fillStyle = b.color;
    ctx.globalAlpha = b.alpha;
    ctx.beginPath();
    for (let i = 0; i + 1 < b.pts.length; i += 2) {
      const x = b.pts[i] ?? 0;
      const y = b.pts[i + 1] ?? 0;
      ctx.moveTo(x + b.r, y);
      ctx.arc(x, y, b.r, 0, TAU);
    }
    ctx.fill();
  }
  for (const ring of rings) {
    ctx.globalAlpha = ring.alpha;
    ctx.strokeStyle = ring.color;
    ctx.lineWidth = 1.6 * thin;
    ctx.beginPath();
    ctx.arc(ring.x, ring.y, ring.r, 0, TAU);
    ctx.stroke();
  }

  // The nodes themselves
  for (const n of G.nodes.values()) {
    const col = n.you ? COL.ink : colorOf(n.s?.agent);
    const live = !!n.s && isLive(n.s, wall);
    const fireAge = n.fire ? (now - n.fire) / 900 : 2;
    const focus = G.sel === n.id || (hover?.type === 'node' && hover.n === n);
    ctx.globalAlpha = 1;
    if (live || fireAge < 1) {
      ctx.shadowColor = col;
      ctx.shadowBlur = (live ? 20 + 8 * Math.sin(now / 420) : 22 * (1 - fireAge)) * k;
    }
    ctx.fillStyle = col;
    ctx.beginPath();
    ctx.arc(n.x, n.y, n.r, 0, TAU);
    ctx.fill();
    ctx.shadowBlur = 0;
    if (!live && !n.you) {
      // Idle or finished: hollow
      ctx.fillStyle = COL.bg;
      ctx.globalAlpha = 0.72;
      ctx.beginPath();
      ctx.arc(n.x, n.y, n.r * 0.58, 0, TAU);
      ctx.fill();
    }
    if (fireAge < 1) {
      ctx.globalAlpha = 1 - fireAge;
      ctx.strokeStyle = col;
      ctx.lineWidth = 2 * thin;
      ctx.beginPath();
      ctx.arc(n.x, n.y, n.r + 4 + fireAge * 26, 0, TAU);
      ctx.stroke();
    }
    if (focus) {
      ctx.globalAlpha = 1;
      ctx.strokeStyle = COL.ink;
      ctx.lineWidth = 2 * thin;
      ctx.beginPath();
      ctx.arc(n.x, n.y, n.r + 4, 0, TAU);
      ctx.stroke();
    }
  }

  // Names, at a fixed size on screen
  ctx.textAlign = 'center';
  ctx.lineJoin = 'round';
  const write = (text: string, x: number, y: number, font: string, color: string) => {
    ctx.font = font;
    ctx.globalAlpha = 1;
    ctx.lineWidth = 4 / k;
    ctx.strokeStyle = COL.bg;
    ctx.strokeText(text, x, y);
    ctx.fillStyle = color;
    ctx.fillText(text, x, y);
  };
  for (const n of G.nodes.values()) {
    const sub = isSub(n);
    const focus = G.sel === n.id || (hover?.type === 'node' && hover.n === n);
    if (sub && !focus && k < 1.25) continue;
    const y = n.y - clusterR(n) - 7 / k;
    const title = n.s && !sub && (focus || k >= 0.95 || G.nodes.size <= 14) ? clip(titleOf(n.s), 34) : '';
    if (title) write(title, n.x, y, `${11.5 / k}px ${COL.font}`, COL.mute);
    write(nameOf(n.s), n.x, y - (title ? 15 / k : 0), `600 ${12.5 / k}px ${COL.font}`, n.you ? COL.ink : colorOf(n.s?.agent));
  }
  ctx.globalAlpha = 1;
}

function frame(now: number): void {
  if (!running) return;
  frameId = requestAnimationFrame(frame);
  if (document.hidden) return;
  if (G.alpha) tick();
  const fitting = !G.touched && fit(false);
  const wall = Date.now();
  let lively = G.alpha > 0 || fitting || G.pulses.length > 0;
  if (!lively) {
    for (const n of G.nodes.values()) {
      if ((n.s && isLive(n.s, wall)) || (n.fire && now - n.fire < 900)) lively = true;
    }
  }
  if (!lively) {
    for (const [id, at] of born) {
      if (now - at < 1800) lively = true;
      else born.delete(id);
    }
  }
  if (lively || G.dirty) {
    G.dirty = false;
    draw(now);
  }
}

function pulse(from: string, to: string, color: string): void {
  const src = G.nodes.get(from);
  if (!src || !G.nodes.has(to)) return;
  const now = performance.now();
  src.fire = now;
  G.pulses.push({ from, to, color, t0: now });
  if (G.pulses.length > 60) G.pulses.shift();
}

/** A new event: its node lights up and, for a task or an answer, something travels along the line. */
function onFresh(ev: AgentEvent): void {
  const now = performance.now();
  born.set(ev.id, now);
  const n = G.nodes.get(ev.sid);
  if (n) n.fire = now;
  const s = store.sessions.get(ev.sid);
  if (!s || (ev.kind !== 'user' && ev.kind !== 'say')) return;
  const src = isTop(s) ? YOU : sourceOf(s);
  if (!src) return;
  if (ev.kind === 'user') pulse(src, s.key, src === YOU ? COL.ink : colorOf(store.sessions.get(src)?.agent));
  else pulse(s.key, src, COL[s.agent]);
}

// ---------------- pointer ----------------

function hit(px: number, py: number): Hit | null {
  const x = (px - G.tx) / G.k;
  const y = (py - G.ty) / G.k;
  const ns = [...G.nodes.values()].reverse();
  for (const n of ns) if (Math.hypot(x - n.x, y - n.y) <= n.r + 3 / G.k) return { type: 'node', n };
  for (const n of ns) {
    if (n.you || Math.hypot(x - n.x, y - n.y) > clusterR(n) + 8) continue;
    const near = { ev: null as AgentEvent | null, d: 7 / Math.min(1, G.k) };
    eachDot(n, (ev, dx, dy) => {
      const d = Math.hypot(x - dx, y - dy);
      if (d < near.d) Object.assign(near, { ev, d });
    });
    if (near.ev) return { type: 'dot', n, ev: near.ev };
  }
  for (const l of G.links) {
    const p = G.nodes.get(l.a);
    const q = G.nodes.get(l.b);
    if (!p || !q) continue;
    const c = ctrlPt(p, q, l.kind);
    for (let u = 0.08; u < 0.93; u += 0.04) {
      const at = curvePt(p, c, q, u);
      if (Math.hypot(x - at.x, y - at.y) < 7 / G.k) return { type: 'link', l };
    }
  }
  return null;
}

function showTip(h: Hit | null, px: number, py: number): void {
  const tip = $('#agTip');
  if (!h) {
    tip.hidden = true;
    return;
  }
  let head: string;
  let body: string;
  let agent: AgentTool | 'you';
  if (h.type === 'dot') {
    head = `${clock(h.ev.ts)} · ${nameOf(h.n.s)} · ${h.ev.label}`;
    body = clip(h.ev.text || h.ev.out || h.ev.images.map((i) => i.name).join(', '), 260);
    agent = h.ev.agent;
  } else if (h.type === 'node') {
    const s = h.n.s;
    head = s ? `${nameOf(s)} · ${stateOf(s)}` : t.agents.you;
    body = s ? clip(titleOf(s), 200) : t.agents.youHint;
    agent = s?.agent ?? 'you';
  } else {
    const b = store.sessions.get(h.l.b);
    head = `${nameOf(store.sessions.get(h.l.a))} → ${nameOf(b)}${h.l.weak ? ` (${t.agents.probable})` : ''}`;
    body = clip(b?.ask?.text ?? (b ? titleOf(b) : ''), 260);
    agent = b?.agent ?? 'you';
  }
  tip.dataset.agent = agent;
  tip.innerHTML = `<b>${esc(head)}</b><span>${esc(body)}</span>`;
  tip.hidden = false;
  tip.style.left = `${Math.max(8, Math.min(px + 14, G.W - tip.offsetWidth - 8))}px`;
  tip.style.top = `${Math.max(8, py + 16 + tip.offsetHeight > G.H ? py - tip.offsetHeight - 12 : py + 16)}px`;
}

function bindCanvas(): void {
  const cv = $<HTMLCanvasElement>('#agCanvas');
  let ptr: { x: number; y: number; moved: boolean; h: Hit | null; tx: number; ty: number } | null = null;

  cv.addEventListener('pointerdown', (e) => {
    cv.setPointerCapture(e.pointerId);
    ptr = { x: e.offsetX, y: e.offsetY, moved: false, h: hit(e.offsetX, e.offsetY), tx: G.tx, ty: G.ty };
  });
  cv.addEventListener('pointermove', (e) => {
    G.dirty = true;
    if (!ptr) {
      G.hover = hit(e.offsetX, e.offsetY);
      cv.style.cursor = G.hover ? 'pointer' : 'grab';
      showTip(G.hover, e.offsetX, e.offsetY);
      return;
    }
    const dx = e.offsetX - ptr.x;
    const dy = e.offsetY - ptr.y;
    if (!ptr.moved && Math.hypot(dx, dy) < 4) return;
    ptr.moved = true;
    G.touched = true;
    showTip(null, 0, 0);
    cv.style.cursor = 'grabbing';
    if (ptr.h?.type === 'node') {
      const n = ptr.h.n;
      n.x = (e.offsetX - G.tx) / G.k;
      n.y = (e.offsetY - G.ty) / G.k;
      n.pin = true;
      G.drag = n;
      G.alpha = Math.max(G.alpha, 0.3);
    } else {
      G.tx = ptr.tx + dx;
      G.ty = ptr.ty + dy;
    }
  });
  cv.addEventListener('pointerup', () => {
    const p = ptr;
    ptr = null;
    G.drag = null;
    cv.style.cursor = 'grab';
    if (!p || p.moved) return;
    const h = p.h;
    if (!h) select('');
    else if (h.type === 'dot') select(h.n.id, h.ev.id);
    else if (h.type === 'node') select(h.n.id);
    else select(h.l.b);
  });
  cv.addEventListener('pointerleave', () => {
    G.hover = null;
    G.dirty = true;
    showTip(null, 0, 0);
  });
  cv.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      G.touched = true;
      G.dirty = true;
      const k = Math.min(4, Math.max(0.12, G.k * Math.exp(-e.deltaY * 0.0015)));
      const wx = (e.offsetX - G.tx) / G.k;
      const wy = (e.offsetY - G.ty) / G.k;
      G.k = k;
      G.tx = e.offsetX - wx * k;
      G.ty = e.offsetY - wy * k;
    },
    { passive: false },
  );
}

/** Shows everything again and lets the nodes the user placed move freely. */
function refit(): void {
  G.touched = false;
  for (const n of G.nodes.values()) if (!n.you) n.pin = false;
  G.alpha = Math.max(G.alpha, 0.4);
  G.dirty = true;
}

// ---------------- detail panel ----------------

function select(id: string, evId = ''): void {
  G.sel = id;
  G.selEv = evId;
  G.dirty = true;
  const panel = $('#agPanel');
  if (!id) {
    panel.hidden = true;
    P.id = '';
    P.cards.clear();
    // Nothing to keep of a closed panel: its texts and pictures can be long.
    $('#agExchange').innerHTML = $('#agSteps').innerHTML = '';
    return;
  }
  const fresh = P.id !== id;
  panel.hidden = false;
  P.id = id;
  renderPanel(fresh);
  if (fresh) $('#agBody').scrollTop = 0;
  if (!evId) return;
  const card = $('#agSteps').querySelector<HTMLElement>(`[data-ag-card="${CSS.escape(evId)}"]`);
  if (!card) return;
  setOpen(card, true);
  card.classList.add('flash');
  card.scrollIntoView({ block: 'center' });
  setTimeout(() => card.classList.remove('flash'), 1800);
}

function setOpen(card: HTMLElement, open: boolean): void {
  const id = card.dataset.agCard ?? '';
  if (open) openCards.add(id);
  else openCards.delete(id);
  card.classList.toggle('open', open);
  const more = card.querySelector('.ag-more');
  if (more) more.textContent = open ? t.agents.showLess : t.agents.showAll;
}

function cardHtml(ev: AgentEvent): string {
  const prose = ev.kind === 'say' || ev.kind === 'user' || ev.kind === 'think' || ev.kind === 'status';
  const long = ev.text.length > 560 || lineCount(ev.text) > 7 || ev.out.length > 300 || lineCount(ev.out) > 4;
  const open = openCards.has(ev.id);
  const meta = [ev.meta, clock(ev.ts)].filter(Boolean).join(' · ');
  const tag = prose ? 'div' : 'pre';
  const pics = ev.images
    .map(
      (i) => `<button type="button" class="ag-img" data-ag-img="${esc(i.id)}" title="${esc(i.name)}"><span>${esc(i.name)}</span></button>`,
    )
    .join('');
  return `<article class="ag-card k-${ev.kind}${ev.err ? ' err' : ''}${long ? ' long' : ''}${open ? ' open' : ''}" data-ag-card="${esc(ev.id)}"${ev.to ? ` data-to="${ev.to}"` : ''}>
      <header><span class="ag-lbl">${esc(ev.label)}</span><span class="ag-meta">${esc(meta)}</span></header>
      ${ev.text ? `<${tag} class="ag-txt">${esc(ev.text)}</${tag}>` : ''}
      ${pics ? `<div class="ag-imgs">${pics}</div>` : ''}
      ${ev.out ? `<pre class="ag-out">${esc(ev.out)}</pre>` : ''}
      ${long ? `<button type="button" class="ag-more" data-ag-more>${open ? t.agents.showLess : t.agents.showAll}</button>` : ''}
    </article>`;
}

function exchangeHtml(
  kind: 'ask' | 'reply',
  title: string,
  link: AgentSession | null,
  said: AgentSaid | null | undefined,
  empty: string,
  from: string,
): string {
  const go = link ? `<button type="button" class="ag-link" data-ag-go="${esc(link.key)}">${esc(nameOf(link))}</button>` : '';
  return `<section class="ag-x ${kind}" data-from="${from}">
      <h3><span>${esc(title)}</span>${go}${said ? `<time>${clock(said.ts)}</time>` : ''}</h3>
      <div class="ag-x-body${said ? '' : ' none'}">${esc(said ? said.text : empty)}</div>
    </section>`;
}

function relatedHtml(s: AgentSession): string {
  const state = isLive(s) ? `<span class="ag-live">${esc(t.agents.working)}</span>` : esc(stateOf(s));
  const note = s.weak && !s.parent ? ` · ${esc(t.agents.probableLink)}` : '';
  return `<button type="button" class="ag-rel" data-agent="${s.agent}" data-ag-go="${esc(s.key)}">
      <span class="ag-chip">#${s.n}</span><span class="ag-rel-t">${esc(`${AGENT[s.agent]} · ${titleOf(s)}`)}</span>
      <span class="ag-rel-m">${state}${note}</span></button>`;
}

const closeBtn = () => `<button type="button" class="ag-close" data-ag-close aria-label="${esc(t.common.close)}">×</button>`;

/** Paints the detail panel; `full` rebuilds the step list instead of adding what is new. */
function renderPanel(full: boolean): void {
  if (!P.id) return;
  const panel = $('#agPanel');
  const head = $('#agHead');
  const exchange = $('#agExchange');
  const steps = $('#agSteps');
  // Rebuilding would lose a text selection in progress.
  const selecting = !full && !!window.getSelection()?.toString();
  const ag = t.agents;

  if (P.id === YOU) {
    panel.dataset.agent = 'you';
    head.innerHTML = `<h2>${esc(ag.you)}</h2>${closeBtn()}<p class="ag-pt">${esc(ag.youPanel)}</p>`;
    const mine = [...store.sessions.values()].filter((s) => isTop(s) && inScope(s)).sort((a, b) => b.last - a.last);
    if (!selecting) exchange.innerHTML = mine.map((s) => exchangeHtml('ask', ag.youAskedTo, s, s.ask, ag.noAsk, 'you')).join('');
    steps.innerHTML = '';
    P.cards.clear();
    return;
  }

  const s = store.sessions.get(P.id);
  if (!s) return;
  panel.dataset.agent = s.agent;
  const meta = [stateOf(s), shortDir(s.cwd), s.model, s.tokens ? ag.tokens(fmt(s.tokens)) : ''].filter(Boolean).join(' · ');
  // A way in from here: leave only the conversation this session belongs to.
  const top = rootOf(store.sessions, s);
  const only =
    store.sessions.get(top)?.agent !== 'claude'
      ? ''
      : conversation === top
        ? `<button type="button" class="ag-link" data-ag-only="${ALL}">${esc(ag.showAllConversations)}</button>`
        : `<button type="button" class="ag-link" data-ag-only="${esc(top)}">${esc(ag.onlyThis)}</button>`;
  head.innerHTML = `<h2>${esc(nameOf(s))}</h2>${closeBtn()}<p class="ag-pt">${esc(titleOf(s))}</p><p class="ag-pm">${esc(meta)}</p>${only}`;

  if (!selecting) {
    const src = store.sessions.get(sourceOf(s)) ?? null;
    const waiting = isLive(s) ? ag.waiting : ag.noReply;
    const parts: string[] = [];
    if (isTop(s)) {
      parts.push(exchangeHtml('ask', ag.youAsked, null, s.ask, ag.noAsk, 'you'));
      parts.push(exchangeHtml('reply', ag.lastReply, null, s.reply, waiting, s.agent));
    } else {
      const title = !src ? ag.taskReceived : s.weak && !s.parent ? ag.toldByProbable : ag.toldBy;
      parts.push(exchangeHtml('ask', title, src, s.ask, ag.askOutOfSight, src?.agent ?? ''));
      parts.push(exchangeHtml('reply', ag.replied(AGENT[s.agent]), null, s.reply, waiting, s.agent));
    }
    const kids = [...store.sessions.values()]
      .filter((x) => (x.from === s.key && !x.parent) || x.parent === s.key)
      .sort((a, b) => a.last - b.last);
    if (kids.length) {
      parts.push(
        `<div class="ag-rels"><h3>${esc(s.agent === 'claude' ? ag.delegated : ag.subagents)}</h3>${kids.map(relatedHtml).join('')}</div>`,
      );
    }
    const scrolls = [...exchange.querySelectorAll('.ag-x-body')].map((b) => b.scrollTop);
    exchange.innerHTML = parts.join('');
    if (!full) {
      exchange.querySelectorAll('.ag-x-body').forEach((b, i) => {
        b.scrollTop = scrolls[i] ?? 0;
      });
    }
  }

  const list = (store.bySession.get(s.key) ?? []).slice(-STEPS_SHOWN);
  if (full) {
    steps.innerHTML = `<h3 class="ag-steps-h">${esc(ag.steps)}</h3>${[...list].reverse().map(cardHtml).join('')}`;
    P.cards = new Map(list.map((ev) => [ev.id, ev.rev]));
  } else {
    const top = steps.firstElementChild;
    for (const ev of list) {
      const rev = P.cards.get(ev.id);
      if (rev === ev.rev) continue;
      if (rev === undefined) top?.insertAdjacentHTML('afterend', cardHtml(ev));
      else {
        const old = steps.querySelector(`[data-ag-card="${CSS.escape(ev.id)}"]`);
        if (old) old.outerHTML = cardHtml(ev);
      }
      P.cards.set(ev.id, ev.rev);
    }
  }
  watchImages(steps);
}

/** Repaints the panel soon (many changes arrive together). */
function queuePanel(): void {
  if (!P.id || P.timer) return;
  P.timer = setTimeout(() => {
    P.timer = undefined;
    renderPanel(false);
  }, 250);
}

// Images are read from disk only when their card scrolls into view.
function watchImages(root: Element): void {
  imageWatch ??= new IntersectionObserver(
    (entries) => {
      for (const e of entries) {
        if (!e.isIntersecting) continue;
        imageWatch?.unobserve(e.target);
        void loadImage(e.target as HTMLButtonElement);
      }
    },
    { root: $('#agBody'), rootMargin: '200px' },
  );
  for (const b of root.querySelectorAll('.ag-img:not([data-seen])')) {
    b.setAttribute('data-seen', '');
    imageWatch.observe(b);
  }
}

async function imageUrl(id: string): Promise<string> {
  let url = images.get(id);
  if (!url) {
    url = await commands.agentsImage(id);
    images.set(id, url);
    // A handful of pictures is plenty to keep around.
    const oldest = images.keys().next();
    if (images.size > 24 && !oldest.done) images.delete(oldest.value);
  }
  return url;
}

async function loadImage(btn: HTMLButtonElement): Promise<void> {
  try {
    const url = await imageUrl(btn.dataset.agImg ?? '');
    btn.innerHTML = `<img src="${esc(url)}" alt="${esc(btn.title)}">`;
  } catch {
    btn.classList.add('failed');
    btn.disabled = true;
  }
}

async function showImage(id: string, name: string): Promise<void> {
  try {
    const url = await imageUrl(id);
    dialog(
      `<h3>${esc(name)}</h3><img class="ag-big" src="${esc(url)}" alt="${esc(name)}"><div class="btns"><button class="btn primary" value="cancel">${t.common.close}</button></div>`,
    );
  } catch (e) {
    dialog(
      `<h3>${esc(name)}</h3><p>${esc(errorText(e))}</p><div class="btns"><button class="btn primary" value="cancel">${t.common.close}</button></div>`,
    );
  }
}

function bindPanel(): void {
  $('#agPanel').addEventListener('click', (e) => {
    const b = (e.target as Element).closest<HTMLButtonElement>('button');
    if (!b) return;
    const ds = b.dataset;
    if (ds.agClose !== undefined) select('');
    else if (ds.agOnly) setConversation(ds.agOnly);
    else if (ds.agGo) {
      select(ds.agGo);
      centerOn(ds.agGo);
    } else if (ds.agMore !== undefined) {
      const card = b.closest<HTMLElement>('.ag-card');
      if (card) setOpen(card, !card.classList.contains('open'));
    } else if (ds.agImg) void showImage(ds.agImg, b.title);
  });
}

// ---------------- bar and status ----------------

function renderEmpty(): void {
  const empty = $('#agEmpty');
  empty.hidden = G.nodes.size > 0;
  if (empty.hidden) return;
  const ag = t.agents;
  const [title, text] = failure
    ? [ag.failedTitle, failure]
    : !loaded
      ? [ag.reading, ag.readingText]
      : store.sessions.size
        ? [ag.emptyTitle, ag.emptyProject]
        : [ag.emptyTitle, ag.emptyText(hours)];
  empty.innerHTML = `<div class="empty-ico">◎</div><b>${esc(title)}</b><span class="muted">${esc(text)}</span>`;
}

function renderBar(): void {
  const list = projectsOf(store.sessions.values());
  const options = [
    { v: ALL, label: t.agents.allProjects, badge: String(store.sessions.size) },
    ...list.map((p) => ({
      v: p.path,
      label: projectName(p.path),
      hint: p.path,
      badge: String(p.sessions),
      color: ownerOf(p.path)?.color ?? undefined,
    })),
  ];
  const sig = JSON.stringify([project, options, t.agents.projectTag]);
  const box = $('#agProject');
  // Not while its list is open: the picker would lose it.
  if (sig !== barSig && !box.querySelector('.pick-btn[aria-expanded="true"]')) {
    barSig = sig;
    box.innerHTML = pickerHtml({ value: project, tag: t.agents.projectTag, options });
  }
  renderConversations();
  $$('#agHours button').forEach((b) => b.classList.toggle('on', Number(b.dataset.v) === hours));

  const now = Date.now();
  const shown = [...store.sessions.values()].filter(inScope);
  const working = shown.filter((s) => isLive(s, now)).length;
  const status = $('#agStatus');
  status.classList.toggle('bad', !!failure);
  status.textContent = failure
    ? t.agents.failedTitle
    : !loaded
      ? t.agents.reading
      : `${t.agents.sessions(shown.length)} · ${t.agents.workingNow(working)}`;
}

/** The picker of Claude Code conversations of the chosen project. */
function renderConversations(): void {
  const list = conversationsOf(store.sessions, project);
  if (conversation !== ALL && !list.some((c) => c.session.key === conversation)) conversation = ALL;
  const now = Date.now();
  const options = [
    { v: ALL, label: t.agents.allConversations, badge: String(list.length) },
    ...list.map((c) => ({
      v: c.session.key,
      label: clip(titleOf(c.session), 60),
      hint: `${nameOf(c.session)} · ${stateOf(c.session, now)}`,
      badge: c.agents ? String(c.agents) : undefined,
      color: isLive(c.session, now) ? COL.claude : undefined,
    })),
  ];
  const sig = JSON.stringify([conversation, options, t.agents.conversationTag]);
  const box = $('#agConversation');
  if (sig !== convSig && !box.querySelector('.pick-btn[aria-expanded="true"]')) {
    convSig = sig;
    box.innerHTML = pickerHtml({ value: conversation, tag: t.agents.conversationTag, options });
  }
}

/** Redraws the graph for a new choice of what to show. */
function rescope(): void {
  G.touched = false;
  // What was under the pointer is somewhere else now.
  G.hover = null;
  showTip(null, 0, 0);
  syncGraph();
  // A different set of nodes: settle before showing, so it does not open in motion.
  G.alpha = 1;
  for (let i = 0; i < 300 && G.alpha; i++) tick();
  renderBar();
  if (P.id) renderPanel(false);
}

/** Shows one Claude Code conversation with what it launched, or all of them with ALL. */
function setConversation(next: string): void {
  conversation = next;
  localStorage.setItem('agents:conversation', next);
  const sel = store.sessions.get(G.sel);
  if (sel && !inScope(sel)) select('');
  rescope();
}

function setProject(next: string): void {
  project = next;
  localStorage.setItem('agents:project', next);
  conversation = ALL;
  localStorage.setItem('agents:conversation', ALL);
  select('');
  rescope();
}

/** How far back to look: 1, 4, 12 or 24 hours. */
export function setHours(n: number): void {
  if (!HOURS.includes(n) || n === hours) return;
  hours = n;
  localStorage.setItem('agents:hours', String(n));
  loaded = false;
  renderBar();
  renderEmpty();
}

// ---------------- life cycle ----------------

/** Whether the view was closed (asked again after every wait: it changes meanwhile). */
const stopped = (): boolean => !running;

async function poll(): Promise<void> {
  pollTimer = undefined;
  if (!running) return;
  try {
    const delta = await commands.agentsPoll(store.epoch, store.cursor, hours);
    if (stopped()) return;
    const first = !loaded;
    const { reset, fresh } = applyDelta(store, delta);
    loaded = true;
    failure = '';
    if (reset || first) {
      born.clear();
      G.pulses = [];
      const next = pickProject(projectsOf(store.sessions.values()), localStorage.getItem('agents:project'));
      if (next !== project || reset) {
        project = next;
        G.touched = false;
      }
      // The conversation chosen last time, while it is still there.
      const saved = localStorage.getItem('agents:conversation') ?? ALL;
      conversation = conversationsOf(store.sessions, project).some((c) => c.session.key === saved) ? saved : ALL;
    }
    if (reset || delta.sessions.length || delta.events.length) {
      const before = G.nodes.size;
      syncGraph();
      if (!before && G.nodes.size) {
        G.alpha = 1;
        for (let i = 0; i < 900 && G.alpha; i++) tick();
        fit(true);
      }
      if (!reset && !first) fresh.forEach(onFresh);
      if (reset && P.id) {
        if (P.id === YOU || store.sessions.has(P.id)) renderPanel(true);
        else select('');
      } else queuePanel();
    }
    renderBar();
  } catch (e) {
    failure = errorText(e);
    renderBar();
    renderEmpty();
  }
  if (!stopped()) pollTimer = setTimeout(() => void poll(), document.hidden ? POLL_HIDDEN_MS : POLL_MS);
}

/** The view was opened: start reading and drawing. */
export function start(): void {
  if (!bound) {
    bound = true;
    bindCanvas();
    bindPanel();
    $('#agFit').addEventListener('click', refit);
    $('#agProject').addEventListener('pick', (e) => setProject((e as PickEvent).detail.value));
    $('#agConversation').addEventListener('pick', (e) => setConversation((e as PickEvent).detail.value));
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && running && G.sel && !document.querySelector('dialog[open]')) select('');
    });
  }
  render();
  if (running) return;
  running = true;
  loaded = false;
  failure = '';
  renderBar();
  renderEmpty();
  void poll();
  frameId = requestAnimationFrame(frame);
}

/** Another view was opened: stop, and let the backend forget what it read. */
export function stop(): void {
  if (!running) return;
  running = false;
  clearTimeout(pollTimer);
  clearTimeout(P.timer);
  P.timer = undefined;
  cancelAnimationFrame(frameId);
  void commands.agentsStop().catch(() => undefined);
  // The texts read are not needed while the view is closed; the nodes keep their place.
  Object.assign(store, newStore());
  images.clear();
  born.clear();
  openCards.clear();
  select('');
}

/** Called on every repaint of the panel (new state, theme, language, window size). */
export function render(): void {
  COL.bg = cssVar('bg-surface');
  COL.ink = cssVar('ink');
  COL.mute = cssVar('ink-3');
  COL.claude = cssVar('claude');
  COL.codex = cssVar('codex');
  COL.gemini = cssVar('gemini');
  COL.err = cssVar('critical');
  COL.font = cssVar('font-sans') || 'sans-serif';
  G.dirty = true;
  if (!bound) return;
  renderBar();
  renderEmpty();
  if (P.id) renderPanel(false);
}
