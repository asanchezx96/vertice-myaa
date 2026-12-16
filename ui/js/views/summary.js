'use strict';
// ==========================================================================
// Vértice — Home (summary view)
// ==========================================================================

window.Vertice.views.summary = (() => {
  const V = window.Vertice;
  const HEAVY_TOK = 150000;
  const HEAVY_WITHIN = 6 * 3600e3;

  function statusPill(list) {
    const ws = list.flatMap((a) => (a.live && a.live.windows) || []);
    if (!ws.length) return `<span class="pill neutral">${L('No data', 'Sin datos')}</span>`;
    const top = Math.max(...ws.map((w) => w.pct || 0));
    const [cls, txt] = top >= 90 ? ['bad', L('Near the limit', 'Cerca del límite')] : top >= 70 ? ['mid', L('High usage', 'Uso alto')] : ['ok', L('Available', 'Disponible')];
    return `<span class="pill ${cls}" title="${L('Highest limit right now', 'Límite más alto actualmente')}: ${V.pct(Math.round(top))}">${txt}</span>`;
  }

  function meterHtml(w, color) {
    const pct = Math.max(0, Math.min(100, w.pct || 0));
    const label = w.minutes === 300 ? L('5-hour window', 'Periodo de 5 horas')
      : w.minutes === 10080 && ['seven_day', 'secondary'].includes(w.key) ? L('Weekly limit', 'Límite semanal')
        : w.label.replace(/^Gemini\s+[\d.]+\s+/, '');
    const warn = pct >= 90 ? ' warn' : '';
    const eta = w.eta && w.eta > Date.now()
      ? `<span class="eta" title="${L('Projection from your average pace in this window', 'Proyección basada en tu ritmo medio de este periodo')}">⚠ ${L('At this pace you reach 100%', 'Al ritmo actual alcanzarás el 100 %')} ${V.rel(w.eta)} (${V.time(w.eta)})</span>` : '';
    const resetTitle = w.resetsAt
      ? `${L('Resets to 0% on', 'Se reinicia a 0 % el')} ${V.esc(new Date(w.resetsAt).toLocaleString(V.locale(), { weekday: 'long', hour: '2-digit', minute: '2-digit' }))}` : '';
    return `<div class="meter">
      <span class="lbl" title="${V.esc(label)}">${V.esc(label)}</span>
      <span class="v${warn}">${V.pct(Math.round(pct))} <span class="muted">${L('used', 'usado')}</span></span>
      <div class="bar" role="meter" aria-valuenow="${pct}" aria-valuemin="0" aria-valuemax="100" aria-label="${V.esc(label)}"><i style="width:${pct}%;background:${pct >= 90 ? 'var(--critical)' : color}"></i></div>
      <span class="reset" title="${resetTitle}">${w.resetsAt ? `${L('Resets', 'Se renueva')} ${V.rel(w.resetsAt)}` : ''}</span>${eta}
    </div>`;
  }

  function profileBlock(name, a, color, many) {
    let ws = (a.live && a.live.windows) || [];
    if (name === 'gemini') ws = [...ws].sort((x, y) => y.pct - x.pct);
    const key = `${name}|${a.id}`;
    const limit = V.ui.expanded[key] ? 99 : name === 'gemini' ? 3 : 2;
    let meters = ws.slice(0, limit).map((w) => meterHtml(w, color)).join('');
    if (!ws.length) {
      meters = `<div class="note">${a.warning
        ? `<span class="warn">${V.esc(a.warning)}</span>`
        : a.signedIn === false
          ? L('Not signed in. Set it up in <button class="linkbtn" data-view="accounts">Accounts</button>.', 'Sesión no conectada. Puedes configurarla en <button class="linkbtn" data-view="accounts">Cuentas</button>.')
          : L('No recent readings. Limits appear as soon as you use this tool.', 'Sin lecturas recientes. Los límites aparecerán en cuanto utilices esta herramienta.')}</div>`;
    }
    if (ws.length > limit) meters += `<button class="more" data-expand="${V.esc(key)}">${L(`Show ${ws.length - limit} more`, `Ver ${ws.length - limit} más`)}</button>`;
    const who = name === 'gemini' ? a.email : a.label;
    return `<div class="pblock">
      <div class="phead">${many || name === 'gemini' ? `<b title="${V.esc(a.email)}">${V.esc(who || '')}</b>` : ''}${a.plan ? `<span class="chip" title="${V.esc(a.plan)}">${V.esc(a.plan.split(' · ')[0])}</span>` : ''}${V.stale(a.live)}</div>
      <div class="meters">${meters}</div>
    </div>`;
  }

  function summaryCard(name) {
    const S = V.data.S, p = S.providers[name], color = V.cssVar(name);
    const list = p.profiles;
    const blocks = list.length
      ? list.map((a) => profileBlock(name, a, color, list.length > 1)).join('')
      : `<div class="note">${V.esc(p.liveError || L('No active sign-in', 'Sin sesión activa'))}</div>`;
    const agg = S.usage && S.usage[name];
    const today = V.sumRange(agg, V.lastDays(1));
    const week = V.sumRange(agg, V.lastDays(7));
    return `<article class="card">
      <div class="card-head">
        <span class="dot" style="background:${color}"></span>
        <h2>${V.NAMES[name]}</h2>
        ${statusPill(list)}
        ${name === 'gemini' ? '' : `<button class="who" data-view="accounts" title="${L('Manage accounts', 'Administrar cuentas')}">${list.length} ${list.length === 1 ? L('account', 'cuenta') : L('accounts', 'cuentas')} ›</button>`}
      </div>
      ${blocks}${V.formatWarn(name)}
      <div class="mini">
        <span>${L('Today', 'Hoy')} <b>${V.fmt(V.tokTotal(today))}</b> ${V.usdHtml(window.Pricing.aggCost(agg, V.lastDays(1)))}</span>
        <span>${L('7 days', '7 días')} <b>${V.fmt(V.tokTotal(week))}</b> ${V.usdHtml(window.Pricing.aggCost(agg, V.lastDays(7)))}</span>
        ${V.help(`${V.tokHelp()} ${V.costNote()}`)}
      </div>
    </article>`;
  }

  function renderStart() {
    const S = V.data.S, F = V.data.F, el = V.$('#start');
    const connected = S.accounts.some((a) => ['claude', 'codex'].some((t) => a[t] && a[t].own && a[t].signedIn));
    const hasProject = !!(F && F.entries.length);
    const used = !!S.lastScanAt && ['claude', 'codex'].some((t) => V.tokTotal(V.sumRange(S.usage && S.usage[t], V.lastDays(30))) > 0);
    const steps = [
      {
        done: connected,
        t: L('Connect an account', 'Conecta una cuenta'),
        d: L('Sign in once to Claude Code or Codex from VS Code.', 'Inicia sesión una vez en Claude Code o Codex desde VS Code.'),
        b: `<button class="btn small primary" data-view="accounts">${L('Go to Accounts', 'Ir a Cuentas')}</button>`,
      },
      {
        done: hasProject,
        t: L('Add a project', 'Agrega un proyecto'),
        d: L('Choose a folder and the account it opens with.', 'Elige una carpeta y asigna con qué cuenta debe abrirse.'),
        b: `<button class="btn small primary" data-view="folders">${L('Go to Projects', 'Ir a Proyectos')}</button>`,
      },
      {
        done: used,
        t: L('Start working', 'Empieza a trabajar'),
        d: L('Open your project with the AI: your usage and limits show up here right away.', 'Abre tu proyecto con la IA: aquí verás tu consumo y límites al instante.'),
        b: '',
      },
    ];
    const left = steps.filter((x) => !x.done).length;
    if (!left || F === null || localStorage.getItem('startHidden') === '1') { el.innerHTML = ''; return; }
    const next = steps.findIndex((x) => !x.done);
    el.innerHTML = `<div class="panel start-card">
      <div class="panel-head">
        <h2>${L('Getting started', 'Guía de inicio')}</h2>
        <span class="panel-sub">${L(`${3 - left} of 3 done`, `${3 - left} de 3 completados`)} · <button class="linkbtn" data-start-hide>${L('Hide', 'Ocultar')}</button></span>
      </div>
      <div class="steps">${steps.map((x, i) => `
        <div class="step${x.done ? ' done' : ''}${i === next ? ' next' : ''}">
          <span class="n">${x.done ? '✓' : i + 1}</span>
          <span><b>${x.t}</b><span class="muted">${x.d}</span>${i === next && x.b ? `<span class="sbtn">${x.b}</span>` : ''}</span>
        </div>`).join('')}
      </div>
    </div>`;
  }

  function renderKpis() {
    const S = V.data.S, F = V.data.F;
    let todayTok = 0, todayUsd = 0, weekTok = 0, activeTools = 0;
    const d1 = V.lastDays(1), d7 = V.lastDays(7);
    for (const name of V.CARD_ORDER) {
      const agg = S.usage && S.usage[name];
      const t1 = V.sumRange(agg, d1), t7 = V.sumRange(agg, d7);
      todayTok += V.tokTotal(t1);
      weekTok += V.tokTotal(t7);
      todayUsd += window.Pricing.aggCost(agg, d1).usd;
      const p = S.providers[name];
      if (p && p.profiles.some((a) => a.signedIn !== false && ((a.live && a.live.windows && a.live.windows.length) || a.email))) activeTools++;
    }
    const projCount = F ? F.entries.length : 0;
    V.$('#sumKpis').innerHTML = `
      <div class="kpi-card">
        <span class="kpi-label">${L('Today\'s activity', 'Actividad de hoy')} ${V.help(V.tokHelp())}</span>
        <span class="kpi-val">${V.fmt(todayTok)}</span>
        <span class="kpi-sub">${todayUsd ? `${L('API reference', 'Referencia API')} ≈ ${window.Pricing.fmtUsd(todayUsd)}` : L('tokens processed', 'tokens procesados')}</span>
      </div>
      <div class="kpi-card">
        <span class="kpi-label">${L('Last 7 days', 'Últimos 7 días')}</span>
        <span class="kpi-val">${V.fmt(weekTok)}</span>
        <span class="kpi-sub">${L('Total of the 3 tools', 'Total acumulado de las 3 herramientas')}</span>
      </div>
      <div class="kpi-card">
        <span class="kpi-label">${L('Active tools', 'Herramientas activas')}</span>
        <span class="kpi-val">${activeTools} <span class="muted" style="font-size:15px;font-weight:500">/ 3</span></span>
        <span class="kpi-sub">${projCount} ${projCount === 1 ? L('linked project', 'proyecto vinculado') : L('linked projects', 'proyectos vinculados')}</span>
      </div>`;
  }

  function renderHeavy() {
    const S = V.data.S, el = V.$('#heavy'), now = Date.now();
    const rows = ((S.usage && S.usage.sessions) || [])
      .filter((sn) => sn.turn && now - sn.last < HEAVY_WITHIN)
      .map((sn) => {
        const [model, c] = sn.turn, ctx = c.in + c.cr + c.cw, p = window.Pricing.price(model);
        return { sn, model, ctx, warm: p ? (ctx * p.cr) / 1e6 : null, cold: p ? (ctx * (p.cw || p.i)) / 1e6 : null };
      })
      .filter((r) => r.ctx >= HEAVY_TOK)
      .sort((a, b) => b.ctx - a.ctx)
      .slice(0, 6);

    el.hidden = !rows.length;
    if (!rows.length) return;
    const title = (sn) => (sn.title && sn.title.startsWith('The following is the Codex agent history') ? L('Codex automatic review', 'Revisión automática de Codex') : sn.title);
    el.innerHTML = `<div class="panel-head">
        <h2>💡 ${rows.length === 1
          ? L('One conversation has a very long context', 'Una conversación tiene un contexto muy extenso')
          : L(`${rows.length} conversations have a very long context`, `${rows.length} conversaciones tienen un contexto muy extenso`)}</h2>
        <span class="panel-sub">${L('Each new message uses more quota than the one before', 'Cada mensaje nuevo consume más cuota que el anterior')}</span>
      </div>
      <div class="table-wrap"><table class="stable">
        <thead><tr><th>${L('Conversation', 'Conversación')}</th><th>${L('Project', 'Proyecto')}</th><th>${L('Tool', 'Herramienta')}</th><th title="${L('Context the AI reads again with every message', 'Volumen de contexto que la IA relee en cada mensaje')}">${L('Context', 'Contexto')}</th><th title="${V.esc(V.costNote())}">${L('Per message', 'Por mensaje')} ≈</th></tr></thead>
        <tbody>${rows.map((r) => `<tr>
          <td class="stitle" title="${V.esc(title(r.sn) || '')}">${title(r.sn) ? V.esc(title(r.sn)) : `<span class="muted">${L('(untitled)', '(sin título)')}</span>`}</td>
          <td title="${V.esc(r.sn.cwd || '')}">${V.esc(r.sn.cwd ? r.sn.cwd.split('\\').filter(Boolean).pop() : '—')}</td>
          <td><span class="dot" style="background:${V.cssVar(r.sn.tool)}"></span>${V.NAMES[r.sn.tool]} <span class="muted">· ${V.esc(r.model)}</span></td>
          <td><b>${V.fmt(r.ctx)}</b> tokens</td>
          <td>${r.warm == null ? '<span class="muted">—</span>' : `<span class="usd">${window.Pricing.fmtUsd(r.warm)}</span> <span class="muted tech-only" title="${L('After 5 min idle the cache expires and the context is processed again', 'Tras 5 min de inactividad la caché expira y el contexto se recalcula')}">· ${window.Pricing.fmtUsd(r.cold)} ${L('without cache', 'sin caché')}</span>`}</td>
        </tr>`).join('')}</tbody>
      </table></div>
      <div class="callout" style="margin-top:12px">
        <span>✨</span>
        <span>${L(
          '<b>Tip:</b> type <code>/compact</code> in that conversation to summarize it, or start a new conversation to save quota and get faster answers.',
          '<b>Recomendación:</b> escribe <code>/compact</code> dentro de esa conversación para resumirla, o inicia una conversación nueva para ahorrar cuota y obtener respuestas más rápidas.',
        )}</span>
      </div>`;
  }

  function updateSidebarStatus() {
    const S = V.data.S, el = V.$('#sideStatus');
    if (!S || !el) return;
    const ws = ['claude', 'codex']
      .flatMap((k) => (S.providers[k] && S.providers[k].profiles) || [])
      .flatMap((a) => (a.live && a.live.windows) || [])
      .filter((w) => w.minutes === 300 || w.minutes === 10080);
    if (!ws.length) {
      el.innerHTML = `<span class="sdot"></span><span>${L('No readings yet', 'Sin lecturas aún')}</span>`;
      return;
    }
    const top = Math.max(...ws.map((w) => w.pct || 0));
    const p = V.pct(Math.round(top));
    const [cls, txt] = top >= 90 ? ['bad', `${L('High limit', 'Límite alto')} (${p})`]
      : top >= 70 ? ['mid', `${L('High usage', 'Uso elevado')} (${p})`]
        : ['ok', `${L('Quota available', 'Cuota disponible')} (${p})`];
    el.innerHTML = `<span class="sdot ${cls}"></span><span>${txt}</span>`;
  }

  function render() {
    renderStart();
    renderKpis();
    V.$('#sumCards').innerHTML = V.CARD_ORDER.map(summaryCard).join('');
    renderHeavy();
    V.$('#sumLegend').innerHTML = V.charts.legendHtml();
    V.charts.renderBarChart(V.$('#sumChart'), V.lastDays(14), true);
  }

  return { render, updateSidebarStatus };
})();
