'use strict';
// ==========================================================================
// Vértice — Shared state, constants and formatting helpers
// ==========================================================================

window.Vertice = (() => {
  const ORDER = ['codex', 'claude', 'gemini'];
  const CARD_ORDER = ['claude', 'codex', 'gemini'];
  const NAMES = { claude: 'Claude', codex: 'Codex', gemini: 'Gemini' };

  const VIEWS = ['summary', 'usage', 'accounts', 'folders', 'settings'];

  // Texts depend on the interface language (js/i18n.js), so they are functions.
  const title = (v) => ({
    summary: L('Home', 'Inicio'),
    usage: L('Activity', 'Actividad'),
    accounts: L('Accounts', 'Cuentas'),
    folders: L('Projects', 'Proyectos'),
    settings: L('Settings', 'Ajustes'),
  }[v]);

  const subtitle = (v) => ({
    summary: L('Your available limits and a summary of recent activity.', 'Estado de tus límites disponibles y resumen de actividad reciente.'),
    usage: L('Your usage by day, project, conversation and hour.', 'Consulta tu consumo por día, proyecto, conversación y horario.'),
    accounts: L('Manage your Claude Code, Codex and Gemini sign-ins.', 'Administra tus sesiones de Claude Code, Codex y Gemini.'),
    folders: L('Link your folders and workspaces to open each one with its account.', 'Vincula tus carpetas y workspaces para abrir cada uno con su cuenta.'),
    settings: L('Alerts, shortcuts, backups and privacy.', 'Personaliza avisos, accesos rápidos, copias de seguridad y privacidad.'),
  }[v]);

  const tokHelp = () => L(
    '"Tokens" are pieces of text (about 4 characters) the AI processes when reading and answering. 1M is one million.',
    'Los «tokens» son fragmentos de texto (aproximadamente 4 caracteres) que la IA procesa al leer y responder. 1 M equivale a un millón.',
  );
  const costNote = () => L(
    'Estimate at the public pay-per-use (API) price. With a monthly subscription (Pro, Plus, Max…) it is only a reference.',
    'Estimación según tarifa pública por uso (API). Si utilizas una suscripción mensual (Pro, Plus, Max…), este valor sirve únicamente como referencia.',
  );
  const locale = () => window.I18n.locale();

  const ui = {
    view: localStorage.getItem('view') || 'summary',
    subtabs: {
      usage: localStorage.getItem('subtab:usage') || 'overview',
      accounts: localStorage.getItem('subtab:accounts') || 'list',
      folders: localStorage.getItem('subtab:folders') || 'mine',
      settings: localStorage.getItem('subtab:settings') || 'general',
    },
    range: 7,
    metric: 'all',
    expanded: {},
    tech: localStorage.getItem('tech') === '1',
    theme: localStorage.getItem('theme') || 'auto',
    folderQuery: '',
    allProjects: false,
    allSessions: false,
    placeCosts: {},
  };

  const data = {
    S: null,   // Backend app state
    F: null,   // Folders & profiles state
    SG: [],    // Suggested folders
    GIT: {},   // path -> git info
    B: null,   // Backup state
    MEM: {},   // path -> memory/instruction files
  };

  const $ = (s) => document.querySelector(s);
  const $$ = (s) => document.querySelectorAll(s);
  const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

  const numFmts = {};
  function numFmt(loc) {
    return numFmts[loc] || (numFmts[loc] = {
      plain: new Intl.NumberFormat(loc),
      compact: new Intl.NumberFormat(loc, { notation: 'compact', maximumFractionDigits: 1 }),
    });
  }
  const nf = { format: (n) => numFmt(locale()).plain.format(n) };
  // 12 345 → "12K" / "12 mil"; Spanish says "mil M" for billions.
  const fmt = (n) => (Math.abs(n) < 10000
    ? nf.format(Math.round(n))
    : Math.abs(n) >= 1e9 && window.I18n.lang === 'es'
      ? `${(n / 1e9).toLocaleString('es-ES', { maximumFractionDigits: 2 })} mil M`
      : numFmt(locale()).compact.format(n));
  const pct = (n) => (window.I18n.lang === 'es' ? `${n} %` : `${n}%`);
  const time = (ms) => new Date(ms).toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit' });

  const help = (txt) => `<span class="help" tabindex="0" data-help="${esc(txt)}">?</span>`;
  const cssVar = (k) => getComputedStyle(document.documentElement).getPropertyValue(`--${k}`).trim();

  function dayKey(d) {
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  }

  function lastDays(n) {
    const out = [], d = new Date();
    for (let i = n - 1; i >= 0; i--) {
      const x = new Date(d);
      x.setDate(d.getDate() - i);
      out.push(dayKey(x));
    }
    return out;
  }

  const prevDays = (n) => lastDays(2 * n).slice(0, n);

  function rel(ms) {
    const s = Math.round((ms - Date.now()) / 1000), a = Math.abs(s);
    const txt = a < 60 ? `${a} s`
      : a < 3600 ? `${Math.round(a / 60)} min`
        : a < 86400 ? `${Math.floor(a / 3600)} h ${Math.round((a % 3600) / 60)} min`
          : `${Math.floor(a / 86400)} d ${Math.round((a % 86400) / 3600)} h`;
    return s >= 0 ? L(`in ${txt}`, `en ${txt}`) : L(`${txt} ago`, `hace ${txt}`);
  }

  function durTxt(ms) {
    const m = Math.ceil(Math.max(0, ms) / 60e3);
    return m >= 1440 ? `${Math.floor(m / 1440)} d ${Math.floor((m % 1440) / 60)} h`
      : m >= 60 ? `${Math.floor(m / 60)} h ${m % 60} min`
        : `${m} min`;
  }

  const tokTotal = (r) => (ui.metric === 'io' ? r.in + r.out : r.in + r.out + r.cr + r.cw);
  const zero = () => ({ in: 0, out: 0, cr: 0, cw: 0, n: 0 });
  const addCounts = (t, r) => { t.in += r.in; t.out += r.out; t.cr += r.cr; t.cw += r.cw; t.n += r.n; return t; };

  function sumRange(agg, days) {
    const t = zero();
    if (!agg) return t;
    for (const d of days) {
      for (const m in agg[d] || {}) addCounts(t, agg[d][m]);
    }
    return t;
  }

  function deltaHtml(cur, prev, n) {
    const what = n === 1 ? L('yesterday', 'ayer') : L(`the previous ${n} days`, `los ${n} días anteriores`);
    if (!prev) return cur ? `<span class="delta muted" title="${L('No activity in', 'Sin actividad en')} ${what}">${L('new', 'nuevo')}</span>` : '';
    const d = Math.round((cur / prev - 1) * 100);
    const how = d > 0 ? L('More activity than', 'Más actividad que') : d < 0 ? L('Less activity than', 'Menos actividad que') : L('Same as', 'Igual que');
    return `<span class="delta ${d > 0 ? 'up' : d < 0 ? 'down' : ''}" title="${how} ${what}">${d > 0 ? '▲' : d < 0 ? '▼' : '='} ${pct(Math.abs(d))}</span>`;
  }

  function cacheHtml(r) {
    const base = r.in + r.cr + r.cw;
    if (!base) return '<span class="muted">—</span>';
    const p = Math.round((r.cr / base) * 100);
    return `<span class="${p < 50 ? 'low-cache' : ''}" title="${L('Share of the input read from cache (cheaper)', 'Porcentaje de entrada leída desde caché (menor costo)')}">${pct(p)}</span>`;
  }

  function usdHtml(c) {
    if (!c.usd && c.unpriced) return `<span class="muted" title="${L('Model without a public price', 'Modelo sin tarifa pública registrada')}">—</span>`;
    const t = c.unpriced ? ` title="${L(`Does not include ${fmt(c.unpriced)} tokens of models without a public price`, `No incluye ${fmt(c.unpriced)} tokens de modelos sin tarifa pública`)}"` : '';
    return `<span class="usd"${t}>≈ ${window.Pricing.fmtUsd(c.usd)}${c.unpriced ? '*' : ''}</span>`;
  }

  function formatWarn(name) {
    const e = data.S && data.S.usageErrors && data.S.usageErrors[name];
    return e ? `<div class="fmt-warn" title="${esc(e)}">⚠ ${esc(e)}</div>` : '';
  }

  function within(p, base) {
    const a = p.toLowerCase(), b = base.toLowerCase().replace(/\\+$/, '');
    return a === b || a.startsWith(`${b}\\`);
  }

  function ownerOf(path) {
    let best = null;
    for (const e of (data.F && data.F.entries) || []) {
      if (within(path, e.path) && (!best || e.path.length > best.path.length)) best = e;
    }
    return best;
  }

  function projectRows(days) {
    const rows = [];
    for (const [path, tools] of Object.entries((data.S && data.S.usage && data.S.usage.projects) || {})) {
      const r = { path, name: path.split('\\').filter(Boolean).pop() || path, tools: {}, tok: 0, usd: 0, unpriced: 0, cnt: zero(), prev: 0 };
      for (const t of ['claude', 'codex']) {
        const sum = sumRange(tools[t], days), tok = tokTotal(sum), c = window.Pricing.aggCost(tools[t], days);
        r.tools[t] = tok; r.tok += tok; r.usd += c.usd; r.unpriced += c.unpriced;
        addCounts(r.cnt, sum);
        if (days.length <= 45) r.prev += tokTotal(sumRange(tools[t], prevDays(days.length)));
      }
      if (r.tok) rows.push(r);
    }
    return rows.sort((a, b) => b.usd - a.usd || b.tok - a.tok);
  }

  const stale = (l) => (l && l.fetchedAt && Date.now() - l.fetchedAt > 15 * 60e3
    ? `<span class="note" title="${L('Limits update by themselves when you use the tool', 'Los límites se actualizan automáticamente al utilizar la herramienta')}">${L('read', 'leído')} ${rel(l.fetchedAt)}</span>` : '');

  const needsLogin = (acc) => ['claude', 'codex'].some((t) => acc[t] && acc[t].own && !acc[t].signedIn);

  function toast(msg) {
    const t = document.createElement('div');
    t.className = 'toast';
    t.textContent = msg;
    document.body.appendChild(t);
    setTimeout(() => t.remove(), 3800);
  }

  function dialog(html, onOk) {
    const d = $('#dlg'), f = $('#dlgForm');
    f.innerHTML = html;
    d.showModal();
    f.onsubmit = (e) => {
      const v = e.submitter && e.submitter.value;
      if (v && v !== 'cancel' && onOk) onOk(new FormData(f), v);
    };
  }

  function applyTheme(t) {
    ui.theme = t || 'auto';
    localStorage.setItem('theme', ui.theme);
    if (ui.theme === 'auto') document.documentElement.removeAttribute('data-theme');
    else document.documentElement.setAttribute('data-theme', ui.theme);
  }

  // Initialize theme & tech mode
  applyTheme(ui.theme);
  document.body.classList.toggle('tech', ui.tech);

  return {
    ORDER, CARD_ORDER, NAMES, VIEWS, title, subtitle, tokHelp, costNote, locale,
    ui, data, $, $$, esc, nf, fmt, pct, time, help, cssVar,
    dayKey, lastDays, prevDays, rel, durTxt, tokTotal, zero, addCounts, sumRange,
    deltaHtml, cacheHtml, usdHtml, formatWarn, within, ownerOf, projectRows,
    stale, needsLogin, toast, dialog, applyTheme,
    views: {},
  };
})();
