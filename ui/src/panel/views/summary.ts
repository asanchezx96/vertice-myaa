// Panel: Home (compact limits, slim KPIs, getting started, 14-day trend).
import type { LimitWindow, ProviderProfile, SessionView } from '../../lib/api';
import { cssVar, esc, fmt, lastDays, pct, rel, time } from '../../lib/format';
import { locale, t } from '../../lib/i18n';
import { aggCost, fmtUsd } from '../../lib/pricing';
import { sumRange } from '../../lib/usage';
import { legendHtml, renderBarChart } from '../charts';
import { $, CARD_ORDER, NAMES, data, fixLabel, formatWarn, help, paysPerUse, stale, tokTotal, ui, usdHtml, type Tool } from '../state';

/** Is this the weekly window of Claude ("seven_day") or Codex ("secondary")? */
export const isWeekly = (w: LimitWindow): boolean => w.minutes === 10080 && ['seven_day', 'secondary'].includes(w.key);

const pctOf = (w: LimitWindow): number => w.pct;

function statusPill(list: ProviderProfile[]): string {
  const ws = list.flatMap((a) => a.live.windows);
  if (!ws.length) return `<span class="pill neutral">${list.some(paysPerUse) ? t.common.payPerUse : t.summary.noData}</span>`;
  const top = Math.max(...ws.map(pctOf));
  const [cls, txt] = top >= 90 ? ['bad', t.summary.nearLimit] : top >= 70 ? ['mid', t.common.highUsage] : ['ok', t.summary.available];
  return `<span class="pill ${cls}" title="${esc(t.summary.highestNow)}: ${pct(Math.round(top))}">${txt}</span>`;
}

function meterTile(w: LimitWindow, color: string): string {
  const p = Math.max(0, Math.min(100, pctOf(w)));
  const label = w.minutes === 300 ? t.accounts.fiveHours : isWeekly(w) ? t.accounts.weekly : w.label.replace(/^Gemini\s+[\d.]+\s+/, '');
  const warn = p >= 90 ? ' warn' : '';
  const resetTitle = w.resetsAt
    ? t.summary.resetsOn(new Date(w.resetsAt).toLocaleString(locale(), { weekday: 'long', hour: '2-digit', minute: '2-digit' }))
    : '';
  const sub =
    w.eta && w.eta > Date.now()
      ? `<span class="mt-eta" title="${esc(`${t.summary.etaTitle} (${time(w.eta)})`)}">⚠ 100 % ${rel(w.eta)}</span>`
      : `<span class="mt-sub" title="${esc(resetTitle)}">${w.resetsAt ? `↻ ${esc(rel(w.resetsAt))}` : '—'}</span>`;
  return `<div class="meter-tile">
      <div class="mt-top">
        <span class="mt-lbl" title="${esc(label)}">${esc(label)}</span>
        <span class="mt-pct${warn}">${pct(Math.round(p))}</span>
      </div>
      <div class="bar" role="meter" aria-valuenow="${p}" aria-valuemin="0" aria-valuemax="100" aria-label="${esc(label)}">
        <i style="width:${p}%;background:${p >= 90 ? 'var(--critical)' : color}"></i>
      </div>
      ${sub}
    </div>`;
}

function profileBlock(tool: Tool, a: ProviderProfile, color: string, many: boolean, warning: string | null): string {
  let ws = a.live.windows;
  if (tool === 'gemini') ws = [...ws].sort((x, y) => pctOf(y) - pctOf(x));
  const key = `${tool}|${a.id}`;
  const limit = ui.expanded[key] ? 99 : 2;
  let body: string;
  if (!ws.length) {
    body = `<div class="note">${
      warning
        ? `<span class="warn">${esc(warning)}</span>`
        : !a.signedIn
          ? t.summary.notSignedIn
          : paysPerUse(a)
            ? t.summary.noPlanLimits
            : t.summary.noRecentReadings
    }</div>`;
  } else {
    const slice = ws.slice(0, limit);
    body = `<div class="meter-grid${slice.length === 1 ? ' single' : ''}">${slice.map((w) => meterTile(w, color)).join('')}</div>`;
    if (ws.length > limit) body += `<button class="more" data-expand="${esc(key)}">${t.summary.showMore(ws.length - limit)}</button>`;
  }
  const who = tool === 'gemini' ? a.email : a.label;
  const plan = paysPerUse(a)
    ? `<span class="chip">${a.signIn === 'cloud' ? t.common.cloud : t.common.apiKey}</span>`
    : a.plan
      ? `<span class="chip" title="${esc(a.plan)}">${esc(a.plan.split(' · ')[0])}</span>`
      : '';
  return `<div class="pblock">
      <div class="phead">${many || tool === 'gemini' ? `<b title="${esc(a.email)}">${esc(who)}</b>` : ''}${plan}${stale(a.live)}</div>
      ${body}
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
      <div class="pblocks">${blocks}${formatWarn(tool)}</div>
      <div class="mini">
        <span class="mini-pair">
          <span>${t.common.today} <b>${fmt(tokTotal(sumRange(agg, d1)))}</b></span>
          <span>${t.summary.sevenDays} <b>${fmt(tokTotal(sumRange(agg, d7)))}</b></span>
        </span>
        ${usdHtml(aggCost(agg, d7))}
      </div>
    </article>`;
}

/** What is still missing of the programs, with a button to get each one. */
function programsHtml(): string {
  const st = t.summary.start;
  const rows = (data.P ?? [])
    .filter((x) => x.level === 'error' || x.level === 'warn')
    .map(
      (x) =>
        `<li><b>${esc(x.name)}</b> <span class="muted">${esc(x.fix)}</span>${x.action ? `<button class="btn small" data-fix="${esc(x.action)}">${fixLabel(x.action)}</button>` : ''}</li>`,
    )
    .join('');
  return `<ul class="start-programs">${rows}</ul><button class="btn small primary" data-programs-check>${st.checkAgain}</button>`;
}

export function renderStart(): void {
  const S = data.S;
  const F = data.F;
  const el = $('#start');
  if (!S) return;
  const connected = S.accounts.some((a) => (['claude', 'codex'] as const).some((k) => a[k].own && a[k].signedIn));
  const hasProject = !!F?.entries.length;
  const used = !!S.lastScanAt && (['claude', 'codex'] as const).some((k) => tokTotal(sumRange(S.usage?.[k], lastDays(30))) > 0);
  const st = t.summary.start;
  const go = (text: string, view: string, btn: string) =>
    `<span class="muted">${text}</span><button class="btn small primary" data-view="${view}">${btn} ›</button>`;
  const steps = [
    { done: !data.P?.some((x) => x.level === 'error'), t: st.programs, now: programsHtml },
    { done: connected, t: st.connect, now: () => go(st.connectText, 'accounts', st.goAccounts) },
    { done: hasProject, t: st.add, now: () => go(st.addText, 'folders', st.goProjects) },
    { done: used, t: st.work, now: () => go(st.workText, 'folders', st.openProject) },
  ];
  const next = steps.find((x) => !x.done);
  if (!next || F === null || data.P === null || localStorage.getItem('startHidden') === '1') {
    el.innerHTML = '';
    return;
  }
  el.innerHTML = `<div class="start-strip">
      <span class="start-head">${st.title} (${steps.filter((x) => x.done).length}/${steps.length})</span>
      <div class="start-items">${steps
        .map(
          (x, i) => `
        <span class="start-chip${x.done ? ' done' : ''}${x === next ? ' next' : ''}">
          <span class="n">${x.done ? '✓' : i + 1}</span><span>${x.t}</span>
        </span>`,
        )
        .join('')}
      </div>
      <button class="btn small ghost" data-start-hide>${st.hide}</button>
      <div class="start-now">${next.now()}</div>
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
        <div class="kpi-left">
          <span class="kpi-label">${k.today} ${help(`${t.help.tokens} ${t.help.cost}`)}</span>
          <span class="kpi-sub">${todayUsd ? k.apiReference(fmtUsd(todayUsd)) : k.tokensProcessed}</span>
        </div>
        <span class="kpi-val">${fmt(todayTok)}</span>
      </div>
      <div class="kpi-card">
        <div class="kpi-left">
          <span class="kpi-label">${k.last7}</span>
          <span class="kpi-sub">${k.totalOf3}</span>
        </div>
        <span class="kpi-val">${fmt(weekTok)}</span>
      </div>
      <div class="kpi-card">
        <div class="kpi-left">
          <span class="kpi-label">${k.activeTools}</span>
          <span class="kpi-sub">${k.linkedProjects(projCount)}</span>
        </div>
        <span class="kpi-val">${activeTools}<span class="muted" style="font-size:13px;font-weight:500">/3</span></span>
      </div>`;
}

/** The conversation's title; Codex's automatic reviews get a readable one. */
export const sessionTitle = (sn: Pick<SessionView, 'title'>): string | null =>
  sn.title?.startsWith('The following is the Codex agent history') ? t.common.codexReview : (sn.title ?? null);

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
    el.innerHTML = `<span class="sdot"></span><span class="slbl">${t.common.noReadingsYet}</span>`;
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
  el.innerHTML = `<span class="sdot ${cls}"></span><span class="slbl">${txt}</span>`;
}

export function render(): void {
  renderStart();
  renderKpis();
  $('#sumCards').innerHTML = CARD_ORDER.map(summaryCard).join('');
  $('#sumLegend').innerHTML = legendHtml();
  requestAnimationFrame(() => renderBarChart($('#sumChart'), lastDays(14), true));
}
