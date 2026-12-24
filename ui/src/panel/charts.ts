// Panel: SVG bar chart of daily usage and the activity heatmap.
import { cssVar, esc, fmt } from '../lib/format';
import { t } from '../lib/i18n';
import { sumRange, type Agg } from '../lib/usage';
import { $, NAMES, ORDER, data, tokTotal, ui, type Tool } from './state';

function roundTop(x: number, y: number, w: number, h: number, r: number): string {
  return `M${x},${y + h}V${y + r}Q${x},${y} ${x + r},${y}H${x + w - r}Q${x + w},${y} ${x + w},${y + r}V${y + h}Z`;
}

/** A round step for the axis: 1, 2 or 5 times a power of ten. */
export function niceStep(raw: number): number {
  const p = Math.pow(10, Math.floor(Math.log10(raw || 1)));
  const n = raw / p;
  return (n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10) * p;
}

export const legendHtml = (): string =>
  ORDER.slice()
    .reverse()
    .map((p) => `<span><i style="background:${cssVar(p)}"></i>${NAMES[p]}</span>`)
    .join('');

interface DayRow {
  d: string;
  v: Record<Tool, number>;
  total: number;
}

type Source = (tool: Tool) => Agg | undefined;

/** `of`: where the usage of each tool comes from, its history if it is not said. */
export function renderBarChart(el: HTMLElement | null, days: string[], compact: boolean, of: Source = (p) => data.S?.usage?.[p]): void {
  const S = data.S;
  if (!el || !S) return;
  const W = el.clientWidth || 800;
  const H = el.clientHeight || (compact ? 165 : 240);
  const m = { l: 54, r: 10, t: 10, b: 26 };
  const iw = W - m.l - m.r;
  const ih = H - m.t - m.b;

  const rows: DayRow[] = days.map((d) => {
    const v = { claude: 0, codex: 0, gemini: 0 };
    for (const p of ORDER) v[p] = tokTotal(sumRange(of(p), [d]));
    return { d, v, total: ORDER.reduce((s, p) => s + v[p], 0) };
  });

  if (!rows.some((r) => r.total)) {
    el.innerHTML = `<div class="chart-empty muted">${t.charts.empty}</div>`;
    return;
  }

  const max = Math.max(1, ...rows.map((r) => r.total));
  const step = niceStep(max / (compact ? 2 : 4));
  const top = Math.ceil(max / step) * step;
  const y = (v: number) => m.t + ih - (v / top) * ih;
  const bw = iw / days.length;
  const barW = Math.max(3, Math.min(34, bw * 0.68));

  let g = '';
  for (let v = 0; v <= top + 1e-9; v += step) {
    g += `<line x1="${m.l}" x2="${W - m.r}" y1="${y(v)}" y2="${y(v)}" stroke="${v === 0 ? cssVar('axis') : cssVar('grid')}" stroke-width="1"/>`;
    g += `<text x="${m.l - 8}" y="${y(v) + 4}" text-anchor="end">${fmt(v)}</text>`;
  }

  const labelEvery = Math.ceil(days.length / Math.max(1, Math.floor(iw / 58)));
  rows.forEach((r, i) => {
    const cx = m.l + bw * i + bw / 2;
    let acc = 0;
    const segs = ORDER.filter((p) => r.v[p] > 0);
    segs.forEach((p, k) => {
      const h = (r.v[p] / top) * ih;
      const y0 = y(acc + r.v[p]);
      acc += r.v[p];
      const isTop = k === segs.length - 1;
      const hh = Math.max(0, h - (k > 0 ? 2 : 0));
      if (hh <= 0) return;
      const rx = isTop ? Math.min(4, barW / 2, hh) : 0;
      g += isTop
        ? `<path d="${roundTop(cx - barW / 2, y0, barW, hh, rx)}" fill="${cssVar(p)}"/>`
        : `<rect x="${cx - barW / 2}" y="${y0}" width="${barW}" height="${hh}" fill="${cssVar(p)}"/>`;
    });
    if (i % labelEvery === 0 || i === rows.length - 1) {
      const [, mm = '', dd = ''] = r.d.split('-');
      g += `<text x="${cx}" y="${H - 7}" text-anchor="middle">${t.dayMonth(dd, mm)}</text>`;
    }
    g += `<rect class="hit" data-i="${i}" x="${m.l + bw * i}" y="${m.t}" width="${bw}" height="${ih}" fill="transparent"/>`;
  });

  el.innerHTML = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${esc(t.charts.label)}">${g}</svg>`;
  const tip = $('#tip');
  el.querySelectorAll<SVGRectElement>('.hit').forEach((h) => {
    h.addEventListener('mousemove', (e) => {
      const r = rows[Number(h.dataset.i)];
      if (!r) return;
      const [yy = '', mm = '', dd = ''] = r.d.split('-');
      tip.innerHTML =
        `<div class="t">${t.dayMonth(dd, mm)}/${yy}</div>` +
        ORDER.slice()
          .reverse()
          .map((p) => `<div class="r"><span><i style="background:${cssVar(p)}"></i>${NAMES[p]}</span><b>${fmt(r.v[p])}</b></div>`)
          .join('') +
        `<div class="r"><span>Total</span><b>${fmt(r.total)}</b></div>`;
      tip.hidden = false;
      tip.style.left = `${Math.min(window.innerWidth - tip.offsetWidth - 12, e.clientX + 14)}px`;
      tip.style.top = `${Math.min(window.innerHeight - tip.offsetHeight - 12, e.clientY + 14)}px`;
      h.setAttribute('fill', 'rgba(127,127,127,0.08)');
    });
    h.addEventListener('mouseleave', () => {
      tip.hidden = true;
      h.setAttribute('fill', 'transparent');
    });
  });
}

/** Tokens by weekday (Monday first) and hour over some days. */
export function heatGrid(days: string[]): number[][] {
  const set = new Set(days);
  const grid = Array.from({ length: 7 }, () => Array<number>(24).fill(0));
  for (const tool of ORDER) {
    for (const [k, v] of Object.entries(data.S?.usage?.hours[tool] ?? {})) {
      const d = k.slice(0, 10);
      if (!set.has(d)) continue;
      const row = grid[(new Date(`${d}T00:00:00`).getDay() + 6) % 7];
      const h = Number(k.slice(11, 13));
      if (row) row[h] = (row[h] ?? 0) + (ui.metric === 'io' ? v.io : v.a);
    }
  }
  return grid;
}

export function renderHeat(days: string[]): void {
  const grid = heatGrid(days);
  const max = Math.max(...grid.flat());
  const wd = t.weekdays;
  let cells = '<span></span>' + Array.from({ length: 24 }, (_, h) => `<span class="hh">${h % 3 === 0 ? `${h}h` : ''}</span>`).join('');
  grid.forEach((row, w) => {
    cells +=
      `<span class="wd">${wd[w]}</span>` +
      row
        .map((v, h) => {
          const a = max ? Math.max(v ? 0.1 : 0, v / max) : 0;
          return `<i style="--a:${a.toFixed(3)}" title="${wd[w]} ${h}:00–${h + 1}:00 · ${fmt(v)} tokens"></i>`;
        })
        .join('');
  });
  $('#heat').innerHTML = cells;
  let best: { v: number; w: number; h: number } | null = null;
  grid.forEach((row, w) =>
    row.forEach((v, h) => {
      if (v && (!best || v > best.v)) best = { v, w, h };
    }),
  );
  const b = best as { v: number; w: number; h: number } | null;
  $('#heatNote').textContent = b ? t.charts.busiest(t.weekdaysLong[b.w] ?? '', b.h) : t.charts.noActivity;
}
