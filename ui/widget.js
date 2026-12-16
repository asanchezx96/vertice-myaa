'use strict';
// Floating widget: current limits and the 14-day trend of each tool.
const ORDER = ['claude', 'codex', 'gemini'];
const DAYS = 14;
const fmts = {};
function fmt(n) {
  const loc = window.I18n.locale();
  const f = fmts[loc] || (fmts[loc] = new Intl.NumberFormat(loc, { notation: 'compact', maximumFractionDigits: 1 }));
  return f.format(Math.round(n || 0));
}
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));

function dayKey(d) {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

function series(agg) {
  const out = [];
  const d = new Date();
  d.setDate(d.getDate() - (DAYS - 1));
  for (let i = 0; i < DAYS; i++) {
    const dm = (agg || {})[dayKey(d)] || {};
    let v = 0;
    for (const m in dm) v += (dm[m].in || 0) + (dm[m].out || 0);
    out.push(v);
    d.setDate(d.getDate() + 1);
  }
  return out;
}

function spark(vals, color) {
  const W = 100, H = 22, max = Math.max(...vals, 1);
  const pts = vals.map((v, i) => [(i / (vals.length - 1)) * W, H - 1 - (v / max) * (H - 3)]);
  const line = pts.map((p) => p.map((n) => n.toFixed(1)).join(',')).join(' ');
  return `<svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none">
    <polygon points="0,${H} ${line} ${W},${H}" fill="${color}" fill-opacity=".18"/>
    <polyline points="${line}" fill="none" stroke="${color}" stroke-width="1.5" vector-effect="non-scaling-stroke"/>
  </svg>`;
}

function until(ts) {
  if (!ts) return '';
  const m = Math.max(0, Math.round((ts - Date.now()) / 60000));
  if (m >= 1440) return `${Math.floor(m / 1440)} d ${Math.floor((m % 1440) / 60)} h`;
  if (m >= 60) return `${Math.floor(m / 60)} h ${m % 60} min`;
  return `${m} min`;
}

function render(S) {
  if (S.lang) window.I18n.set(S.lang);
  const el = document.getElementById('w');
  el.innerHTML = ORDER.map((n) => {
    const p = S.providers[n];
    if (!p) return '';
    const color = `var(--${n})`;
    const act = p.profiles.find((a) => a.active);
    let ws = (act && act.live && act.live.windows) || [];
    if (n === 'gemini' && ws.length) ws = [ws.reduce((a, b) => (b.pct > a.pct ? b : a))];
    const gemLbl = ws[0] && ws[0].resetsAt && ws[0].resetsAt - Date.now() <= 5.25 * 3600e3 ? '5 h' : L('Quota', 'Cuota');
    const rows = [[n === 'gemini' ? gemLbl : '5 h', ws[0]], [L('Wk.', 'Sem.'), n === 'gemini' ? null : ws[1]]].filter((r) => r[1]);
    const bar = ([lbl, w]) => {
      const pct = Math.round(w.pct);
      const c = pct >= 90 ? 'var(--critical)' : color;
      const cls = pct >= 90 ? 'warn' : pct >= 70 ? 'mid' : '';
      return `<div class="row"><span class="lbl">${lbl}</span><div class="bar"><i style="width:${Math.min(100, pct)}%;background:${c}"></i></div>
        <span class="pct ${cls}">${pct}%</span></div>`;
    };
    const vals = series(S.usage && S.usage[n]);
    const reset = ws[0] && ws[0].resetsAt ? `<span class="reset">↻ ${until(ws[0].resetsAt)}</span>` : '';
    const head = `<div class="h"><span class="dot" style="background:${color}"></span><span class="name">${esc(p.name)}${act && p.profiles.length > 1 ? ` <span class="acct">· ${esc(act.label)}</span>` : ''}</span>${reset}</div>`;
    const limits = rows.length ? rows.map(bar).join('')
      : `<div class="row empty">${act ? L('No readings yet', 'Sin lecturas aún') : L('Not connected', 'Sin conectar')}</div>`;
    return `<section class="p">${head}${limits}
      <div class="spark">${spark(vals, color)}<span>${L('Today', 'Hoy')} <b>${fmt(vals[vals.length - 1])}</b></span></div></section>`;
  }).join('');
  window.api.widgetHeight(Math.ceil(el.getBoundingClientRect().bottom) + 6);
}

const card = document.getElementById('w');
let down = null;
card.addEventListener('mousedown', (e) => { if (e.button === 0) down = { x: e.screenX, y: e.screenY }; });
card.addEventListener('mousemove', (e) => {
  if (!down || !(e.buttons & 1)) { down = null; return; }
  if (Math.abs(e.screenX - down.x) + Math.abs(e.screenY - down.y) > 3) { down = null; window.api.startDrag(); }
});
card.addEventListener('mouseup', () => { down = null; });
card.addEventListener('dblclick', () => window.api.openPanel());
card.addEventListener('contextmenu', (e) => { e.preventDefault(); window.api.widgetMenu(); });

let last = null;
window.api.onState((s) => { last = s; render(s); });
window.api.getState().then((s) => { last = s; render(s); });
setInterval(() => last && render(last), 60000);
