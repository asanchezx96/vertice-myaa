'use strict';
// ==========================================================================
// Vértice — Activity view (sub-tabs)
// ==========================================================================

window.Vertice.views.usage = (() => {
  const V = window.Vertice;

  function totalsHtml(days) {
    const S = V.data.S;
    return V.CARD_ORDER.map((name) => {
      const t = V.sumRange(S.usage && S.usage[name], days);
      const prev = V.tokTotal(V.sumRange(S.usage && S.usage[name], V.prevDays(days.length)));
      return `<div class="total">
        <div class="th"><span class="dot" style="background:${V.cssVar(name)}"></span>${V.NAMES[name]}${name === 'gemini' ? ` <span class="muted">(${L('approx.', 'aprox.')})</span>` : ''}</div>
        <div class="num">${V.fmt(V.tokTotal(t))} <small>${V.usdHtml(window.Pricing.aggCost(S.usage && S.usage[name], days))}</small> ${V.deltaHtml(V.tokTotal(t), prev, days.length)}</div>
        <div class="sub">tokens ${V.help(`${V.tokHelp()} ${L(
          `The indicator compares with ${days.length === 1 ? 'yesterday' : `the previous ${days.length} days`}: ▲ more usage, ▼ less usage.`,
          `El indicador compara con ${days.length === 1 ? 'ayer' : `los ${days.length} días anteriores`}: ▲ mayor uso, ▼ menor uso.`,
        )}`)} · <b>${V.nf.format(t.n)}</b> ${t.n === 1 ? L('answer', 'respuesta') : L('answers', 'respuestas')}</div>
        <div class="split muted tech-only">
          <span>${L('Input', 'Entrada')} <b>${V.fmt(t.in)}</b></span>
          <span>${L('Output', 'Salida')} <b>${V.fmt(t.out)}</b></span>
          <span>${L('Cache', 'Caché')} <b>${V.fmt(t.cr)}</b> (${V.cacheHtml(t)})</span>
          <span>${L('Calls', 'Llamadas')} <b>${V.fmt(t.n)}</b></span>
        </div>
        ${V.formatWarn(name)}
      </div>`;
    }).join('');
  }

  function accountTag(path) {
    const e = V.ownerOf(path), F = V.data.F;
    if (!e || !F) return '<span class="muted">—</span>';
    const p = F.profiles.find((x) => x.id === e.profile);
    return p ? `<span class="dot" style="background:${p.color || 'var(--axis)'}"></span>${V.esc(p.name)}` : '<span class="muted">—</span>';
  }

  function renderProjects(days) {
    const rows = V.projectRows(days);
    const shown = V.ui.allProjects ? rows : rows.slice(0, 15);
    const cmp = days.length <= 45;
    const tc = V.ui.tech;
    V.$('#projects').innerHTML = `<thead><tr>
      <th>${L('Project', 'Proyecto')}</th><th>${L('Account', 'Cuenta')}</th><th>Claude</th><th>Codex</th>${tc ? `<th>${L('Cache %', 'Caché %')}</th>` : ''}<th>Total</th>${cmp ? `<th title="${L('Compared with the previous period', 'Comparación frente al periodo anterior')}">${L('Change', 'Variación')}</th>` : ''}<th title="${V.esc(V.costNote())}">${L('Reference', 'Referencia')} ≈</th>
    </tr></thead><tbody>` + (shown.length ? shown.map((r) => `<tr>
      <td title="${V.esc(r.path)}"><b>${V.esc(r.name)}</b> <span class="ppath">${V.esc(r.path)}</span></td>
      <td>${accountTag(r.path)}</td>
      <td>${r.tools.claude ? V.fmt(r.tools.claude) : '<span class="subtle">—</span>'}</td>
      <td>${r.tools.codex ? V.fmt(r.tools.codex) : '<span class="subtle">—</span>'}</td>
      ${tc ? `<td>${V.cacheHtml(r.cnt)}</td>` : ''}
      <td><b>${V.fmt(r.tok)}</b></td>
      ${cmp ? `<td>${V.deltaHtml(r.tok, r.prev, days.length)}</td>` : ''}
      <td>${V.usdHtml(r)}</td>
    </tr>`).join('') : `<tr><td colspan="8" class="muted">${L('No project activity in this period.', 'Sin actividad por proyecto en este periodo.')}</td></tr>`) + '</tbody>';
    V.$('#projMore').innerHTML = rows.length > shown.length
      ? `<button class="more" data-proj-all>${L(`Show all ${rows.length} projects`, `Mostrar los ${rows.length} proyectos`)}</button>` : '';
  }

  const sessionTok = (sn) => Object.values(sn.models).reduce((t, r) => t + V.tokTotal(r), 0);

  function renderSessions(days) {
    const S = V.data.S;
    const from = new Date(`${days[0]}T00:00:00`).getTime();
    const rows = ((S.usage && S.usage.sessions) || [])
      .filter((sn) => sn.last >= from)
      .map((sn) => {
        const c = window.Pricing.modelsCost(sn.models);
        const main = Object.entries(sn.models).sort((a, b) => V.tokTotal(b[1]) - V.tokTotal(a[1]))[0];
        const title = sn.title && sn.title.startsWith('The following is the Codex agent history')
          ? L('Codex automatic review', 'Revisión automática de Codex') : sn.title;
        return { ...sn, title, usd: c.usd, unpriced: c.unpriced, tok: sessionTok(sn), model: main ? main[0] : '' };
      })
      .sort((a, b) => b.usd - a.usd || b.tok - a.tok);

    const shown = V.ui.allSessions ? rows : rows.slice(0, 15);
    const when = (ms) => new Date(ms).toLocaleString(V.locale(), { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' });
    V.$('#sessions').innerHTML = `<thead><tr>
      <th>${L('Conversation', 'Conversación')}</th><th>${L('Project', 'Proyecto')}</th><th>${L('Tool', 'Herramienta')}</th><th>${L('Last activity', 'Última actividad')}</th><th>${L('Model', 'Modelo')}</th><th>Tokens</th><th title="${V.esc(V.costNote())}">${L('Reference', 'Referencia')} ≈</th>
    </tr></thead><tbody>` + (shown.length ? shown.map((r) => {
      const proj = r.cwd ? r.cwd.split('\\').filter(Boolean).pop() : '—';
      return `<tr>
        <td class="stitle" title="${V.esc(r.title || '')}\n${V.esc(r.id)}">${r.title ? V.esc(r.title) : `<span class="muted">${L('(untitled)', '(sin título)')}</span>`}</td>
        <td title="${V.esc(r.cwd || '')}">${V.esc(proj)}</td>
        <td><span class="dot" style="background:${V.cssVar(r.tool)}"></span>${V.NAMES[r.tool]}</td>
        <td title="${L('Started on', 'Iniciada el')} ${V.esc(when(r.first))}">${V.esc(when(r.last))}</td>
        <td class="muted">${V.esc(r.model)}</td>
        <td>${V.fmt(r.tok)}</td>
        <td><b>${V.usdHtml(r)}</b></td>
      </tr>`;
    }).join('') : `<tr><td colspan="7" class="muted">${L('No conversations in this period.', 'Sin conversaciones registradas en este periodo.')}</td></tr>`) + '</tbody>';
    V.$('#sessMore').innerHTML = rows.length > shown.length
      ? `<button class="more" data-sess-all>${L(`Show all ${rows.length} conversations`, `Mostrar las ${rows.length} conversaciones`)}</button>` : '';
  }

  function renderModels(days) {
    const S = V.data.S, rows = [];
    for (const p of V.CARD_ORDER) {
      const agg = S.usage && S.usage[p];
      if (!agg) continue;
      const by = {};
      for (const d of days) {
        for (const mdl in agg[d] || {}) {
          const r = agg[d][mdl], t = by[mdl] || (by[mdl] = V.zero());
          V.addCounts(t, r);
        }
      }
      for (const mdl in by) rows.push({ p, mdl, ...by[mdl] });
    }
    rows.sort((a, b) => V.tokTotal(b) - V.tokTotal(a));
    V.$('#models').innerHTML = `<thead><tr>
      <th>${L('Tool', 'Herramienta')}</th><th>${L('Model', 'Modelo')}</th><th>${L('Calls', 'Llamadas')}</th><th>${L('Input', 'Entrada')}</th><th>${L('Output', 'Salida')}</th><th>${L('Cache read', 'Caché leída')}</th><th>${L('Cache write', 'Caché escrita')}</th><th>${L('Cache %', 'Caché %')}</th><th>Total</th><th title="${V.esc(V.costNote())}">${L('Reference', 'Referencia')} ≈</th>
    </tr></thead><tbody>` + (rows.length ? rows.map((r) => {
      const c = window.Pricing.cost(r.mdl, r);
      return `<tr>
        <td><span class="dot" style="background:${V.cssVar(r.p)}"></span>${V.NAMES[r.p]}</td>
        <td>${V.esc(r.mdl)}</td>
        <td>${V.nf.format(r.n)}</td>
        <td>${V.fmt(r.in)}</td>
        <td>${V.fmt(r.out)}</td>
        <td>${V.fmt(r.cr)}</td>
        <td>${V.fmt(r.cw)}</td>
        <td>${V.cacheHtml(r)}</td>
        <td><b>${V.fmt(V.tokTotal(r))}</b></td>
        <td>${c == null ? '<span class="muted">—</span>' : window.Pricing.fmtUsd(c)}</td>
      </tr>`;
    }).join('') : `<tr><td colspan="10" class="muted">${L('No activity in this period.', 'Sin actividad registrada en este periodo.')}</td></tr>`) + '</tbody>';
    V.$('#tableNote').textContent = V.ui.metric === 'io'
      ? L('Total = input + output', 'Total = entrada + salida')
      : L('Total = input + output + cache', 'Total = entrada + salida + caché');
  }

  function render() {
    const days = V.lastDays(V.ui.range);
    const active = V.ui.subtabs.usage || 'overview';
    if (active === 'overview') {
      V.$('#totals').innerHTML = totalsHtml(days);
      V.$('#legend').innerHTML = V.charts.legendHtml();
      V.charts.renderBarChart(V.$('#chart'), V.lastDays(Math.max(7, V.ui.range)), false);
    } else if (active === 'projects') {
      renderProjects(days);
    } else if (active === 'sessions') {
      renderSessions(days);
    } else if (active === 'hours') {
      V.charts.renderHeat(days);
    } else if (active === 'models') {
      renderModels(days);
    }
  }

  return { render };
})();
