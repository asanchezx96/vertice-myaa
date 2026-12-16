'use strict';
// ==========================================================================
// Vértice — SVG charts and activity heatmap
// ==========================================================================

window.Vertice.charts = (() => {
  const V = window.Vertice;
  // Monday first.
  const WD = () => L(['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'], ['lun', 'mar', 'mié', 'jue', 'vie', 'sáb', 'dom']);
  const WD_LONG = () => L(
    ['Mondays', 'Tuesdays', 'Wednesdays', 'Thursdays', 'Fridays', 'Saturdays', 'Sundays'],
    ['los lunes', 'los martes', 'los miércoles', 'los jueves', 'los viernes', 'los sábados', 'los domingos'],
  );
  // dd/mm in Spanish, mm/dd in English.
  const dayMonth = (dd, mm) => (window.I18n.lang === 'es' ? `${dd}/${mm}` : `${mm}/${dd}`);

  function roundTop(x, y, w, h, r) {
    return `M${x},${y + h}V${y + r}Q${x},${y} ${x + r},${y}H${x + w - r}Q${x + w},${y} ${x + w},${y + r}V${y + h}Z`;
  }

  function niceStep(raw) {
    const p = Math.pow(10, Math.floor(Math.log10(raw || 1))), n = raw / p;
    return (n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10) * p;
  }

  const legendHtml = () => V.ORDER.slice().reverse()
    .map((p) => `<span><i style="background:${V.cssVar(p)}"></i>${V.NAMES[p]}</span>`).join('');

  function renderBarChart(el, days, compact) {
    const S = V.data.S;
    if (!el || !S) return;
    const W = el.clientWidth || 800, H = el.clientHeight || (compact ? 165 : 240);
    const m = { l: 54, r: 10, t: 10, b: 26 };
    const iw = W - m.l - m.r, ih = H - m.t - m.b;

    const rows = days.map((d) => {
      const v = {};
      for (const p of V.ORDER) v[p] = V.tokTotal(V.sumRange(S.usage && S.usage[p], [d]));
      return { d, v, total: V.ORDER.reduce((s, p) => s + v[p], 0) };
    });

    if (!rows.some((r) => r.total)) {
      el.innerHTML = `<div class="chart-empty muted">${L(
        'No activity in this period. Data shows up by itself when you use Claude Code, Codex or Gemini.',
        'Sin actividad registrada en este periodo. Los datos aparecerán automáticamente al utilizar Claude Code, Codex o Gemini.',
      )}</div>`;
      return;
    }

    const max = Math.max(1, ...rows.map((r) => r.total));
    const step = niceStep(max / (compact ? 2 : 4));
    const top = Math.ceil(max / step) * step;
    const y = (v) => m.t + ih - (v / top) * ih;
    const bw = iw / days.length;
    const barW = Math.max(3, Math.min(34, bw * 0.68));

    let g = '';
    for (let v = 0; v <= top + 1e-9; v += step) {
      g += `<line x1="${m.l}" x2="${W - m.r}" y1="${y(v)}" y2="${y(v)}" stroke="${v === 0 ? V.cssVar('axis') : V.cssVar('grid')}" stroke-width="1"/>`;
      g += `<text x="${m.l - 8}" y="${y(v) + 4}" text-anchor="end">${V.fmt(v)}</text>`;
    }

    const labelEvery = Math.ceil(days.length / Math.max(1, Math.floor(iw / 58)));
    rows.forEach((r, i) => {
      const cx = m.l + bw * i + bw / 2;
      let acc = 0;
      const segs = V.ORDER.filter((p) => r.v[p] > 0);
      segs.forEach((p, k) => {
        const h = (r.v[p] / top) * ih, y0 = y(acc + r.v[p]);
        acc += r.v[p];
        const isTop = k === segs.length - 1, hh = Math.max(0, h - (k > 0 ? 2 : 0));
        if (hh <= 0) return;
        const rx = isTop ? Math.min(4, barW / 2, hh) : 0;
        g += isTop
          ? `<path d="${roundTop(cx - barW / 2, y0, barW, hh, rx)}" fill="${V.cssVar(p)}"/>`
          : `<rect x="${cx - barW / 2}" y="${y0}" width="${barW}" height="${hh}" fill="${V.cssVar(p)}"/>`;
      });
      if (i % labelEvery === 0 || i === rows.length - 1) {
        const [, mm, dd] = r.d.split('-');
        g += `<text x="${cx}" y="${H - 7}" text-anchor="middle">${dayMonth(dd, mm)}</text>`;
      }
      g += `<rect class="hit" data-i="${i}" x="${m.l + bw * i}" y="${m.t}" width="${bw}" height="${ih}" fill="transparent"/>`;
    });

    el.innerHTML = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${L('Daily usage by tool', 'Consumo diario por herramienta')}">${g}</svg>`;
    const tip = V.$('#tip');
    el.querySelectorAll('.hit').forEach((h) => {
      h.addEventListener('mousemove', (e) => {
        const r = rows[+h.dataset.i], [yy, mm, dd] = r.d.split('-');
        tip.innerHTML = `<div class="t">${dayMonth(dd, mm)}/${yy}</div>`
          + V.ORDER.slice().reverse().map((p) => `<div class="r"><span><i style="background:${V.cssVar(p)}"></i>${V.NAMES[p]}</span><b>${V.fmt(r.v[p])}</b></div>`).join('')
          + `<div class="r"><span>Total</span><b>${V.fmt(r.total)}</b></div>`;
        tip.hidden = false;
        tip.style.left = `${Math.min(window.innerWidth - tip.offsetWidth - 12, e.clientX + 14)}px`;
        tip.style.top = `${Math.min(window.innerHeight - tip.offsetHeight - 12, e.clientY + 14)}px`;
        h.setAttribute('fill', 'rgba(127,127,127,0.08)');
      });
      h.addEventListener('mouseleave', () => { tip.hidden = true; h.setAttribute('fill', 'transparent'); });
    });
  }

  function renderHeat(days) {
    const S = V.data.S;
    const set = new Set(days), grid = Array.from({ length: 7 }, () => Array(24).fill(0));
    for (const t of V.ORDER) {
      const h = (S.usage && S.usage.hours && S.usage.hours[t]) || {};
      for (const k in h) {
        const d = k.slice(0, 10);
        if (!set.has(d)) continue;
        grid[(new Date(`${d}T00:00:00`).getDay() + 6) % 7][+k.slice(11, 13)] += V.ui.metric === 'io' ? h[k].io : h[k].a;
      }
    }
    const max = Math.max(...grid.flat());
    let cells = '<span></span>' + Array.from({ length: 24 }, (_, h) => `<span class="hh">${h % 3 === 0 ? `${h}h` : ''}</span>`).join('');
    const wd = WD();
    grid.forEach((row, w) => {
      cells += `<span class="wd">${wd[w]}</span>` + row.map((v, h) => {
        const a = max ? Math.max(v ? 0.1 : 0, v / max) : 0;
        return `<i style="--a:${a.toFixed(3)}" title="${wd[w]} ${h}:00–${h + 1}:00 · ${V.fmt(v)} tokens"></i>`;
      }).join('');
    });
    V.$('#heat').innerHTML = cells;
    let best = null;
    grid.forEach((row, w) => row.forEach((v, h) => { if (v && (!best || v > best.v)) best = { v, w, h }; }));
    V.$('#heatNote').textContent = best
      ? L(`Busiest slot: ${WD_LONG()[best.w]} from ${best.h}:00 to ${best.h + 1}:00`, `Franja más activa: ${WD_LONG()[best.w]} de ${best.h}:00 a ${best.h + 1}:00`)
      : L('No activity in this period', 'Sin actividad registrada en este periodo');
  }

  return { legendHtml, renderBarChart, renderHeat };
})();
