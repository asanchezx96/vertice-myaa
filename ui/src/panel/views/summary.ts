// Panel: Home (limits, today's activity, getting started, very long conversations).
import type { LimitWindow, ProviderProfile, SessionView } from '../../lib/api';
import { baseName, cssVar, esc, fmt, lastDays, pct, rel, time } from '../../lib/format';
import { locale, t } from '../../lib/i18n';
import { aggCost, fmtUsd, price } from '../../lib/pricing';
import { sumRange } from '../../lib/usage';
import { legendHtml, renderBarChart } from '../charts';
import { $, CARD_ORDER, NAMES, data, formatWarn, help, stale, tokTotal, ui, usdHtml, type Tool } from '../state';

/** From this much context a conversation counts as heavy… */
const HEAVY_TOK = 150000;
/** …if it was used in the last hours. */
const HEAVY_WITHIN = 6 * 3600e3;

/** Is this the weekly window of Claude ("seven_day") or Codex ("secondary")? */
export const isWeekly = (w: LimitWindow): boolean => w.minutes === 10080 && ['seven_day', 'secondary'].includes(w.key);

const pctOf = (w: LimitWindow): number => w.pct;

function statusPill(list: ProviderProfile[]): string {
  const ws = list.flatMap((a) => a.live.windows);
  if (!ws.length) return `<span class="pill neutral">${t.summary.noData}</span>`;
  const top = Math.max(...ws.map(pctOf));
  const [cls, txt] = top >= 90 ? ['bad', t.summary.nearLimit] : top >= 70 ? ['mid', t.common.highUsage] : ['ok', t.summary.available];
  return `<span class="pill ${cls}" title="${esc(t.summary.highestNow)}: ${pct(Math.round(top))}">${txt}</span>`;
}

function meterHtml(w: LimitWindow, color: string): string {
  const p = Math.max(0, Math.min(100, pctOf(w)));
  const label = w.minutes === 300 ? t.summary.window5h : isWeekly(w) ? t.summary.weeklyLimit : w.label.replace(/^Gemini\s+[\d.]+\s+/, '');
  const warn = p >= 90 ? ' warn' : '';
  const eta =
    w.eta && w.eta > Date.now()
      ? `<span class="eta" title="${esc(t.summary.etaTitle)}">⚠ ${t.summary.eta} ${rel(w.eta)} (${time(w.eta)})</span>`
      : '';
  const resetTitle = w.resetsAt
    ? t.summary.resetsOn(new Date(w.resetsAt).toLocaleString(locale(), { weekday: 'long', hour: '2-digit', minute: '2-digit' }))
    : '';
  return `<div class="meter">
      <span class="lbl" title="${esc(label)}">${esc(label)}</span>
      <span class="v${warn}">${pct(Math.round(p))} <span class="muted">${t.summary.used}</span></span>
      <div class="bar" role="meter" aria-valuenow="${p}" aria-valuemin="0" aria-valuemax="100" aria-label="${esc(label)}"><i style="width:${p}%;background:${p >= 90 ? 'var(--critical)' : color}"></i></div>
      <span class="reset" title="${esc(resetTitle)}">${w.resetsAt ? esc(t.summary.resets(rel(w.resetsAt))) : ''}</span>${eta}
    </div>`;
}

function profileBlock(tool: Tool, a: ProviderProfile, color: string, many: boolean, warning: string | null): string {
  let ws = a.live.windows;
  if (tool === 'gemini') ws = [...ws].sort((x, y) => pctOf(y) - pctOf(x));
  const key = `${tool}|${a.id}`;
  const limit = ui.expanded[key] ? 99 : tool === 'gemini' ? 3 : 2;
  let meters = ws
    .slice(0, limit)
    .map((w) => meterHtml(w, color))
    .join('');
  if (!ws.length) {
    meters = `<div class="note">${
      warning ? `<span class="warn">${esc(warning)}</span>` : !a.signedIn ? t.summary.notSignedIn : t.summary.noRecentReadings
    }</div>`;
  }
  if (ws.length > limit) meters += `<button class="more" data-expand="${esc(key)}">${t.summary.showMore(ws.length - limit)}</button>`;
  const who = tool === 'gemini' ? a.email : a.label;
  const plan = a.plan ? `<span class="chip" title="${esc(a.plan)}">${esc(a.plan.split(' · ')[0])}</span>` : '';
  return `<div class="pblock">
      <div class="phead">${many || tool === 'gemini' ? `<b title="${esc(a.email)}">${esc(who)}</b>` : ''}${plan}${stale(a.live)}</div>
      <div class="meters">${meters}</div>
    </div>`;
}

/** The format warning a tool wrote for this sign-in place (Claude/Codex only). */
function warningOf(tool: Tool, id: string): string | null {
  if (tool === 'gemini') return null;
  return data.S?.accounts.find((acc) => acc.id === id)?.[tool].warning ?? null;
}

function summaryCard(tool: Tool): string {
  const S = data.S;
  if (!S) return '';
  const p = S.providers[tool];
  const color = cssVar(tool);
  const list = p.profiles;
  const blocks = list.length
    ? list.map((a) => profileBlock(tool, a, color, list.length > 1, warningOf(tool, a.id))).join('')
    : `<div class="note">${esc(p.liveError ?? t.summary.noActiveSignIn)}</div>`;
  const agg = S.usage?.[tool];
  const d1 = lastDays(1);
  const d7 = lastDays(7);
  const manage =
    tool === 'gemini'
      ? ''
      : `<button class="who" data-view="accounts" title="${esc(t.summary.manageAccounts)}">${t.summary.accounts(list.length)} ›</button>`;
  return `<article class="card">
      <div class="card-head">
        <span class="dot" style="background:${color}"></span>
        <h2>${NAMES[tool]}</h2>
        ${statusPill(list)}
        ${manage}
      </div>
      ${blocks}${formatWarn(tool)}
      <div class="mini">
        <span>${t.common.today} <b>${fmt(tokTotal(sumRange(agg, d1)))}</b> ${usdHtml(aggCost(agg, d1))}</span>
        <span>${t.summary.sevenDays} <b>${fmt(tokTotal(sumRange(agg, d7)))}</b> ${usdHtml(aggCost(agg, d7))}</span>
        ${help(`${t.help.tokens} ${t.help.cost}`)}
      </div>
    </article>`;
}

function renderStart(): void {
  const S = data.S;
  const F = data.F;
  const el = $('#start');
  if (!S) return;
  const connected = S.accounts.some((a) => (['claude', 'codex'] as const).some((k) => a[k].own && a[k].signedIn));
  const hasProject = !!F?.entries.length;
  const used = !!S.lastScanAt && (['claude', 'codex'] as const).some((k) => tokTotal(sumRange(S.usage?.[k], lastDays(30))) > 0);
  const st = t.summary.start;
  const steps = [
    {
      done: connected,
      t: st.connect,
      d: st.connectText,
      b: `<button class="btn small primary" data-view="accounts">${st.goAccounts}</button>`,
    },
    { done: hasProject, t: st.add, d: st.addText, b: `<button class="btn small primary" data-view="folders">${st.goProjects}</button>` },
    { done: used, t: st.work, d: st.workText, b: '' },
  ];
  const left = steps.filter((x) => !x.done).length;
  if (!left || F === null || localStorage.getItem('startHidden') === '1') {
    el.innerHTML = '';
    return;
  }
  const next = steps.findIndex((x) => !x.done);
  el.innerHTML = `<div class="panel start-card">
      <div class="panel-head">
        <h2>${st.title}</h2>
        <span class="panel-sub">${st.done(3 - left)} · <button class="linkbtn" data-start-hide>${st.hide}</button></span>
      </div>
      <div class="steps">${steps
        .map(
          (x, i) => `
        <div class="step${x.done ? ' done' : ''}${i === next ? ' next' : ''}">
          <span class="n">${x.done ? '✓' : i + 1}</span>
          <span><b>${x.t}</b><span class="muted">${x.d}</span>${i === next && x.b ? `<span class="sbtn">${x.b}</span>` : ''}</span>
        </div>`,
        )
        .join('')}
      </div>
    </div>`;
}

function renderKpis(): void {
  const S = data.S;
  if (!S) return;
  let todayTok = 0;
  let todayUsd = 0;
  let weekTok = 0;
  let activeTools = 0;
  const d1 = lastDays(1);
  const d7 = lastDays(7);
  for (const tool of CARD_ORDER) {
    const agg = S.usage?.[tool];
    todayTok += tokTotal(sumRange(agg, d1));
    weekTok += tokTotal(sumRange(agg, d7));
    todayUsd += aggCost(agg, d1).usd;
    if (S.providers[tool].profiles.some((a) => a.signedIn && (a.live.windows.length || a.email))) activeTools++;
  }
  const projCount = data.F?.entries.length ?? 0;
  const k = t.summary.kpi;
  $('#sumKpis').innerHTML = `
      <div class="kpi-card">
        <span class="kpi-label">${k.today} ${help(t.help.tokens)}</span>
        <span class="kpi-val">${fmt(todayTok)}</span>
        <span class="kpi-sub">${todayUsd ? k.apiReference(fmtUsd(todayUsd)) : k.tokensProcessed}</span>
      </div>
      <div class="kpi-card">
        <span class="kpi-label">${k.last7}</span>
        <span class="kpi-val">${fmt(weekTok)}</span>
        <span class="kpi-sub">${k.totalOf3}</span>
      </div>
      <div class="kpi-card">
        <span class="kpi-label">${k.activeTools}</span>
        <span class="kpi-val">${activeTools} <span class="muted" style="font-size:15px;font-weight:500">/ 3</span></span>
        <span class="kpi-sub">${k.linkedProjects(projCount)}</span>
      </div>`;
}

/** The conversation's title; Codex's automatic reviews get a readable one. */
export const sessionTitle = (sn: Pick<SessionView, 'title'>): string | null =>
  sn.title?.startsWith('The following is the Codex agent history') ? t.common.codexReview : (sn.title ?? null);

function renderHeavy(): void {
  const S = data.S;
  const el = $('#heavy');
  const now = Date.now();
  const rows = (S?.usage?.sessions ?? [])
    .filter((sn) => sn.turn && now - sn.last < HEAVY_WITHIN)
    .flatMap((sn) => {
      if (!sn.turn) return [];
      const [model, c] = sn.turn;
      const ctx = c.in + c.cr + c.cw;
      const p = price(model);
      return [{ sn, model, ctx, warm: p ? (ctx * p.cr) / 1e6 : null, cold: p ? (ctx * (p.cw || p.i)) / 1e6 : null }];
    })
    .filter((r) => r.ctx >= HEAVY_TOK)
    .sort((a, b) => b.ctx - a.ctx)
    .slice(0, 6);

  el.hidden = !rows.length;
  if (!rows.length) return;
  const h = t.summary.heavy;
  el.innerHTML = `<div class="panel-head">
        <h2>💡 ${h.title(rows.length)}</h2>
        <span class="panel-sub">${h.sub}</span>
      </div>
      <div class="table-wrap"><table class="stable">
        <thead><tr><th>${t.common.conversation}</th><th>${t.common.project}</th><th>${t.common.tool}</th><th title="${esc(h.contextTitle)}">${h.context}</th><th title="${esc(t.help.cost)}">${h.perMessage} ≈</th></tr></thead>
        <tbody>${rows
          .map((r) => {
            const title = sessionTitle(r.sn);
            const tool = r.sn.tool as Tool;
            return `<tr>
          <td class="stitle" title="${esc(title)}">${title ? esc(title) : `<span class="muted">${t.common.untitled}</span>`}</td>
          <td title="${esc(r.sn.cwd)}">${esc(r.sn.cwd ? baseName(r.sn.cwd) : '—')}</td>
          <td><span class="dot" style="background:${cssVar(tool)}"></span>${NAMES[tool]} <span class="muted">· ${esc(r.model)}</span></td>
          <td><b>${fmt(r.ctx)}</b> tokens</td>
          <td>${
            r.warm == null
              ? '<span class="muted">—</span>'
              : `<span class="usd">${fmtUsd(r.warm)}</span> <span class="muted tech-only" title="${esc(h.cacheExpires)}">· ${fmtUsd(r.cold)} ${h.withoutCache}</span>`
          }</td>
        </tr>`;
          })
          .join('')}</tbody>
      </table></div>
      <div class="callout" style="margin-top:12px">
        <span>✨</span>
        <span>${h.tip}</span>
      </div>`;
}

/** The status line at the bottom of the sidebar. */
export function updateSidebarStatus(): void {
  const S = data.S;
  const el = document.querySelector('#sideStatus');
  if (!S || !el) return;
  const ws = (['claude', 'codex'] as const)
    .flatMap((k) => S.providers[k].profiles)
    .flatMap((a) => a.live.windows)
    .filter((w) => w.minutes === 300 || w.minutes === 10080);
  if (!ws.length) {
    el.innerHTML = `<span class="sdot"></span><span>${t.common.noReadingsYet}</span>`;
    return;
  }
  const top = Math.max(...ws.map(pctOf));
  const p = pct(Math.round(top));
  const [cls, txt] =
    top >= 90
      ? ['bad', t.summary.side.highLimit(p)]
      : top >= 70
        ? ['mid', t.summary.side.highUsage(p)]
        : ['ok', t.summary.side.available(p)];
  el.innerHTML = `<span class="sdot ${cls}"></span><span>${txt}</span>`;
}

export function render(): void {
  renderStart();
  renderKpis();
  $('#sumCards').innerHTML = CARD_ORDER.map(summaryCard).join('');
  renderHeavy();
  $('#sumLegend').innerHTML = legendHtml();
  renderBarChart($('#sumChart'), lastDays(14), true);
}
