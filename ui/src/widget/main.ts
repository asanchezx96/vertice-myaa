// Floating widget: current limits and the 14-day trend of each tool.
import '../../widget.css';

import { commands, onState, startDrag, type AppState, type LimitWindow } from '../lib/api';
import { lastDays } from '../lib/format';
import { apply as applyTexts, locale, setLang, t } from '../lib/i18n';
import { dailyIo } from '../lib/usage';

const ORDER = ['claude', 'codex', 'gemini'] as const;
const DAYS = 14;

const fmts = new Map<string, Intl.NumberFormat>();
function fmt(n: number | undefined): string {
  const loc = locale();
  let f = fmts.get(loc);
  if (!f) fmts.set(loc, (f = new Intl.NumberFormat(loc, { notation: 'compact', maximumFractionDigits: 1 })));
  return f.format(Math.round(n ?? 0));
}
const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c] ?? c);

function spark(vals: number[], color: string): string {
  const W = 100;
  const H = 22;
  const max = Math.max(...vals, 1);
  const line = vals.map((v, i) => [(i / (vals.length - 1)) * W, H - 1 - (v / max) * (H - 3)].map((n) => n.toFixed(1)).join(',')).join(' ');
  return `<svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none">
    <polygon points="0,${H} ${line} ${W},${H}" fill="${color}" fill-opacity=".18"/>
    <polyline points="${line}" fill="none" stroke="${color}" stroke-width="1.5" vector-effect="non-scaling-stroke"/>
  </svg>`;
}

function until(ts: number): string {
  const m = Math.max(0, Math.round((ts - Date.now()) / 60000));
  if (m >= 1440) return `${Math.floor(m / 1440)} d ${Math.floor((m % 1440) / 60)} h`;
  if (m >= 60) return `${Math.floor(m / 60)} h ${m % 60} min`;
  return `${m} min`;
}

function bar([label, w]: [string, LimitWindow], color: string): string {
  const pct = Math.round(w.pct);
  const c = pct >= 90 ? 'var(--critical)' : color;
  const cls = pct >= 90 ? 'warn' : pct >= 70 ? 'mid' : '';
  return `<div class="row"><span class="lbl">${label}</span><div class="bar"><i style="width:${Math.min(100, pct)}%;background:${c}"></i></div>
        <span class="pct ${cls}">${pct}%</span></div>`;
}

const el = document.getElementById('w') as HTMLElement;

function render(S: AppState): void {
  setLang(S.lang);
  el.innerHTML = ORDER.map((tool) => {
    const p = S.providers[tool];
    const color = `var(--${tool})`;
    const act = p.profiles.find((a) => a.active);
    let ws = act?.live.windows ?? [];
    if (tool === 'gemini' && ws.length) ws = [ws.reduce((a, b) => (b.pct > a.pct ? b : a))];
    const first = ws[0];
    const gemLabel = first?.resetsAt && first.resetsAt - Date.now() <= 5.25 * 3600e3 ? '5 h' : t.widget.quota;
    const rows = (
      [
        [tool === 'gemini' ? gemLabel : '5 h', first],
        [t.widget.week, tool === 'gemini' ? undefined : ws[1]],
      ] as [string, LimitWindow | undefined][]
    ).filter((r): r is [string, LimitWindow] => !!r[1]);
    const vals = dailyIo(S.usage?.[tool], lastDays(DAYS));
    const reset = first?.resetsAt ? `<span class="reset">↻ ${until(first.resetsAt)}</span>` : '';
    const who = act && p.profiles.length > 1 ? ` <span class="acct">· ${esc(act.label)}</span>` : '';
    const head = `<div class="h"><span class="dot" style="background:${color}"></span><span class="name">${esc(p.name)}${who}</span>${reset}</div>`;
    const limits = rows.length
      ? rows.map((r) => bar(r, color)).join('')
      : `<div class="row empty">${act ? t.common.noReadingsYet : t.common.notConnected}</div>`;
    return `<section class="p">${head}${limits}
      <div class="spark">${spark(vals, color)}<span>${t.common.today} <b>${fmt(vals[vals.length - 1])}</b></span></div></section>`;
  }).join('');
  void commands.widgetHeight(Math.ceil(el.getBoundingClientRect().bottom) + 6);
}

// Drag to move, double-click for the panel, right-click for the menu.
let down: { x: number; y: number } | null = null;
el.addEventListener('mousedown', (e) => {
  if (e.button === 0) down = { x: e.screenX, y: e.screenY };
});
el.addEventListener('mousemove', (e) => {
  if (!down || !(e.buttons & 1)) {
    down = null;
    return;
  }
  if (Math.abs(e.screenX - down.x) + Math.abs(e.screenY - down.y) > 3) {
    down = null;
    void startDrag();
  }
});
el.addEventListener('mouseup', () => (down = null));
el.addEventListener('dblclick', () => void commands.openPanel());
el.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  void commands.widgetMenu();
});

let last: AppState | null = null;
const show = (s: AppState) => {
  last = s;
  render(s);
};
applyTexts();
void onState(show);
void commands.stateGet().then(show);
setInterval(() => last && render(last), 60000);
