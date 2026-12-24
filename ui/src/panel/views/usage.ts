// Panel: Activity (overview, by project, conversations, chat, hours, by model).
import type { Counts } from '../../lib/api';
import { categoryIn, loadCats, loadProjCats } from '../../lib/categories';
import { baseName, cssVar, esc, fmt, lastDays, num, prevDays } from '../../lib/format';
import { locale, t } from '../../lib/i18n';
import { aggCost, cost, fmtUsd, modelsCost } from '../../lib/pricing';
import { addCounts, sumRange, zero, type Agg } from '../../lib/usage';
import { legendHtml, renderBarChart, renderHeat } from '../charts';
import {
  $,
  CARD_ORDER,
  NAMES,
  cacheHtml,
  data,
  deltaHtml,
  formatWarn,
  help,
  ownerOf,
  projectRows,
  tokTotal,
  ui,
  usdHtml,
  type Tool,
} from '../state';
import { sessionTitle } from './summary';

/** One card per tool. `history`: what its history says, not what the chat has counted. */
function totalsHtml(days: string[], of: (tool: Tool) => Agg | undefined, history = true): string {
  return CARD_ORDER.map((tool) => {
    const agg = of(tool);
    const tot = sumRange(agg, days);
    const prev = tokTotal(sumRange(agg, prevDays(days.length)));
    return `<div class="total">
        <div class="th"><span class="dot" style="background:${cssVar(tool)}"></span>${NAMES[tool]}${history && tool === 'gemini' ? ` <span class="muted">(${t.usage.approx})</span>` : ''}</div>
        <div class="num">${fmt(tokTotal(tot))} <small>${usdHtml(aggCost(agg, days))}</small> ${deltaHtml(tokTotal(tot), prev, days.length)}</div>
        <div class="sub">tokens ${help(`${t.help.tokens} ${t.usage.compareHelp(days.length)}`)} · <b>${num(tot.n)}</b> ${t.usage.answers(tot.n)}</div>
        <div class="split muted tech-only">
          <span>${t.common.input} <b>${fmt(tot.in)}</b></span>
          <span>${t.common.output} <b>${fmt(tot.out)}</b></span>
          <span>${t.common.cache} <b>${fmt(tot.cr)}</b> (${cacheHtml(tot)})</span>
          <span>${t.common.calls} <b>${fmt(tot.n)}</b></span>
        </div>
        ${history ? formatWarn(tool) : ''}
      </div>`;
  }).join('');
}

function accountTag(path: string): string {
  const e = ownerOf(path);
  const p = e && data.F?.profiles.find((x) => x.id === e.profile);
  return p ? `<span class="dot" style="background:${p.color ?? 'var(--axis)'}"></span>${esc(p.name)}` : '<span class="muted">—</span>';
}

const dash = '<span class="subtle">—</span>';

function renderProjects(days: string[]): void {
  const rows = projectRows(days);
  const cmp = days.length <= 45;
  const tc = ui.tech;
  document.querySelectorAll<HTMLButtonElement>('#projGroup button').forEach((b) => b.classList.toggle('on', b.dataset.v === ui.projGroup));

  if (ui.projGroup === 'category') {
    const cats = loadCats();
    const projCats = loadProjCats();
    const byCat = new Map<
      string,
      {
        name: string;
        count: number;
        tools: { claude: number; codex: number };
        tok: number;
        usd: number;
        unpriced: number;
        cnt: Counts;
        prev: number;
      }
    >();
    for (const r of rows) {
      const owner = ownerOf(r.path);
      const cat = (owner ? categoryIn(cats, projCats, owner.path) : '') || categoryIn(cats, projCats, r.path) || '';
      const key = cat || '__none__';
      let g = byCat.get(key);
      if (!g) {
        g = {
          name: cat || t.categories.uncategorized,
          count: 0,
          tools: { claude: 0, codex: 0 },
          tok: 0,
          usd: 0,
          unpriced: 0,
          cnt: zero(),
          prev: 0,
        };
        byCat.set(key, g);
      }
      g.count++;
      g.tools.claude += r.tools.claude;
      g.tools.codex += r.tools.codex;
      g.tok += r.tok;
      g.usd += r.usd;
      g.unpriced += r.unpriced;
      g.prev += r.prev;
      addCounts(g.cnt, r.cnt);
    }
    const grouped = [...byCat.values()].sort((a, b) => b.usd - a.usd || b.tok - a.tok);
    const head = `<thead><tr>
      <th>${t.usage.categoryCol}</th><th>${t.common.project}</th><th>Claude</th><th>Codex</th>${tc ? `<th>${t.common.cachePct}</th>` : ''}<th>Total</th>${cmp ? `<th title="${esc(t.usage.changeTitle)}">${t.usage.change}</th>` : ''}<th title="${esc(t.help.cost)}">${t.common.reference} ≈</th>
    </tr></thead>`;
    const body = grouped.length
      ? grouped
          .map(
            (g) => `<tr>
        <td><b>${esc(g.name)}</b></td>
        <td class="muted">${t.usage.projectsCount(g.count)}</td>
        <td>${g.tools.claude ? fmt(g.tools.claude) : dash}</td>
        <td>${g.tools.codex ? fmt(g.tools.codex) : dash}</td>
        ${tc ? `<td>${cacheHtml(g.cnt)}</td>` : ''}
        <td><b>${fmt(g.tok)}</b></td>
        ${cmp ? `<td>${deltaHtml(g.tok, g.prev, days.length)}</td>` : ''}
        <td>${usdHtml(g)}</td>
      </tr>`,
          )
          .join('')
      : `<tr><td colspan="8" class="muted">${t.usage.noProjectActivity}</td></tr>`;
    $('#projects').innerHTML = `${head}<tbody>${body}</tbody>`;
    $('#projMore').innerHTML = '';
    return;
  }

  const shown = ui.allProjects ? rows : rows.slice(0, 15);
  const head = `<thead><tr>
      <th>${t.common.project}</th><th>${t.common.account}</th><th>Claude</th><th>Codex</th>${tc ? `<th>${t.common.cachePct}</th>` : ''}<th>Total</th>${cmp ? `<th title="${esc(t.usage.changeTitle)}">${t.usage.change}</th>` : ''}<th title="${esc(t.help.cost)}">${t.common.reference} ≈</th>
    </tr></thead>`;
  const body = shown.length
    ? shown
        .map(
          (r) => `<tr>
      <td title="${esc(r.path)}"><b>${esc(r.name)}</b> <span class="ppath">${esc(r.path)}</span></td>
      <td>${accountTag(r.path)}</td>
      <td>${r.tools.claude ? fmt(r.tools.claude) : dash}</td>
      <td>${r.tools.codex ? fmt(r.tools.codex) : dash}</td>
      ${tc ? `<td>${cacheHtml(r.cnt)}</td>` : ''}
      <td><b>${fmt(r.tok)}</b></td>
      ${cmp ? `<td>${deltaHtml(r.tok, r.prev, days.length)}</td>` : ''}
      <td>${usdHtml(r)}</td>
    </tr>`,
        )
        .join('')
    : `<tr><td colspan="8" class="muted">${t.usage.noProjectActivity}</td></tr>`;
  $('#projects').innerHTML = `${head}<tbody>${body}</tbody>`;
  $('#projMore').innerHTML =
    rows.length > shown.length ? `<button class="more" data-proj-all>${t.usage.showAllProjects(rows.length)}</button>` : '';
}

const sumModels = (models: Record<string, Counts>): number => Object.values(models).reduce((n, r) => n + tokTotal(r), 0);

function renderSessions(days: string[]): void {
  const from = new Date(`${days[0] ?? ''}T00:00:00`).getTime();
  const rows = (data.S?.usage?.sessions ?? [])
    .filter((sn) => sn.last >= from)
    .map((sn) => {
      const c = modelsCost(sn.models);
      const main = Object.entries(sn.models).sort((a, b) => tokTotal(b[1]) - tokTotal(a[1]))[0];
      return { ...sn, title: sessionTitle(sn), usd: c.usd, unpriced: c.unpriced, tok: sumModels(sn.models), model: main ? main[0] : '' };
    })
    .sort((a, b) => b.usd - a.usd || b.tok - a.tok);

  const shown = ui.allSessions ? rows : rows.slice(0, 15);
  const when = (ms: number) =>
    new Date(ms).toLocaleString(locale(), { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' });
  const head = `<thead><tr>
      <th>${t.common.conversation}</th><th>${t.common.project}</th><th>${t.common.tool}</th><th>${t.usage.lastActivity}</th><th>${t.common.model}</th><th>Tokens</th><th title="${esc(t.help.cost)}">${t.common.reference} ≈</th>
    </tr></thead>`;
  const body = shown.length
    ? shown
        .map((r) => {
          const tool = r.tool as Tool;
          return `<tr>
        <td class="stitle" title="${esc(r.title)}\n${esc(r.id)}">${r.title ? esc(r.title) : `<span class="muted">${t.common.untitled}</span>`}</td>
        <td title="${esc(r.cwd)}">${esc(r.cwd ? baseName(r.cwd) : '—')}</td>
        <td><span class="dot" style="background:${cssVar(tool)}"></span>${NAMES[tool]}</td>
        <td title="${esc(t.usage.startedOn(when(r.first)))}">${esc(when(r.last))}</td>
        <td class="muted">${esc(r.model)}</td>
        <td>${fmt(r.tok)}</td>
        <td><b>${usdHtml(r)}</b></td>
      </tr>`;
        })
        .join('')
    : `<tr><td colspan="7" class="muted">${t.usage.noConversations}</td></tr>`;
  $('#sessions').innerHTML = `${head}<tbody>${body}</tbody>`;
  $('#sessMore').innerHTML =
    rows.length > shown.length ? `<button class="more" data-sess-all>${t.usage.showAllConversations(rows.length)}</button>` : '';
}

function renderModels(days: string[]): void {
  const rows: (Counts & { tool: Tool; model: string })[] = [];
  for (const tool of CARD_ORDER) {
    const agg = data.S?.usage?.[tool];
    if (!agg) continue;
    const by = new Map<string, Counts>();
    for (const d of days) {
      for (const [model, r] of Object.entries(agg[d] ?? {})) {
        let tot = by.get(model);
        if (!tot) by.set(model, (tot = zero()));
        addCounts(tot, r);
      }
    }
    for (const [model, c] of by) rows.push({ tool, model, ...c });
  }
  rows.sort((a, b) => tokTotal(b) - tokTotal(a));
  const head = `<thead><tr>
      <th>${t.common.tool}</th><th>${t.common.model}</th><th>${t.common.calls}</th><th>${t.common.input}</th><th>${t.common.output}</th><th>${t.usage.cacheRead}</th><th>${t.usage.cacheWrite}</th><th>${t.common.cachePct}</th><th>Total</th><th title="${esc(t.help.cost)}">${t.common.reference} ≈</th>
    </tr></thead>`;
  const body = rows.length
    ? rows
        .map((r) => {
          const c = cost(r.model, r);
          return `<tr>
        <td><span class="dot" style="background:${cssVar(r.tool)}"></span>${NAMES[r.tool]}</td>
        <td>${esc(r.model)}</td>
        <td>${num(r.n)}</td>
        <td>${fmt(r.in)}</td>
        <td>${fmt(r.out)}</td>
        <td>${fmt(r.cr)}</td>
        <td>${fmt(r.cw)}</td>
        <td>${cacheHtml(r)}</td>
        <td><b>${fmt(tokTotal(r))}</b></td>
        <td>${c == null ? '<span class="muted">—</span>' : fmtUsd(c)}</td>
      </tr>`;
        })
        .join('')
    : `<tr><td colspan="10" class="muted">${t.usage.noActivity}</td></tr>`;
  $('#models').innerHTML = `${head}<tbody>${body}</tbody>`;
  $('#tableNote').textContent = ui.metric === 'io' ? t.usage.totalIo : t.usage.totalAll;
}

/** What the chat has spent: Claude Code and Codex leave no history of it. */
function renderChat(days: string[]): void {
  const of = (tool: Tool): Agg | undefined => data.S?.chatUsage[tool];
  $('#chatTotals').innerHTML = totalsHtml(days, of, false);
  const all = zero();
  const usd = { usd: 0, unpriced: 0 };
  for (const tool of CARD_ORDER) {
    addCounts(all, sumRange(of(tool), days));
    const c = aggCost(of(tool), days);
    usd.usd += c.usd;
    usd.unpriced += c.unpriced;
  }
  $('#chatTotal').innerHTML = `${esc(t.usage.chatTotal(fmt(tokTotal(all)), all.n))} · ${usdHtml(usd)}`;
  $('#chatLegend').innerHTML = legendHtml();
  requestAnimationFrame(() => renderBarChart($('#chatChart'), lastDays(Math.max(7, ui.range)), false, of));
}

export function render(): void {
  const days = lastDays(ui.range);
  switch (ui.subtabs.usage ?? 'overview') {
    case 'overview':
      $('#totals').innerHTML = totalsHtml(days, (tool) => data.S?.usage?.[tool]);
      $('#legend').innerHTML = legendHtml();
      requestAnimationFrame(() => renderBarChart($('#chart'), lastDays(Math.max(7, ui.range)), false));
      break;
    case 'projects':
      renderProjects(days);
      break;
    case 'sessions':
      renderSessions(days);
      break;
    case 'chat':
      renderChat(days);
      break;
    case 'hours':
      renderHeat(days);
      break;
    case 'models':
      renderModels(days);
      break;
  }
}
