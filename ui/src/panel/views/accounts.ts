// Panel: Accounts (Claude and Codex sign-in places, plan value, Gemini).
import type { Account, LimitWindow, ToolInfo } from '../../lib/api';
import { durTxt, esc, lastDays, pct } from '../../lib/format';
import { locale, t } from '../../lib/i18n';
import { aggCost, fmtUsd, type Cost } from '../../lib/pricing';
import { pickerHtml, type PickOption } from '../../lib/picker';
import { $, NAMES, data, needsLogin, ownerOf, stale, ui, usdHtml } from '../state';
import { isWeekly } from './summary';

type SignInTool = 'claude' | 'codex';
const SIGN_IN_TOOLS: SignInTool[] = ['claude', 'codex'];

/** Label of a limit window: by its length, so it does not depend on the backend's wording. */
export const windowLabel = (w: LimitWindow): string =>
  w.minutes === 300 ? t.accounts.fiveHours : isWeekly(w) ? t.accounts.weekly : w.label;

function limitsLine(info: ToolInfo): string {
  const ws = info.windows
    .slice(0, 2)
    .map((w) => `${esc(windowLabel(w))}: <b>${pct(Math.round(w.pct))}</b>`)
    .join(' · ');
  if (!ws && info.warning) return `<span class="warn">${esc(info.warning)}</span>`;
  return ws ? `${ws} ${stale(info)}` : `<span class="subtle">${t.accounts.noLimitReadings}</span>`;
}

/** Estimated value of the last 30 days, by "<sign-in place id>|<tool>". */
function placeCosts(): Map<string, Cost> {
  const S = data.S;
  const out = new Map<string, Cost>();
  if (!S) return out;
  const days = lastDays(30);
  for (const [path, tools] of Object.entries(S.usage?.projects ?? {})) {
    const e = ownerOf(path);
    const acc = S.accounts.find((a) => a.id === (e ? e.profile : '')) ?? S.accounts[0];
    if (!acc) continue;
    for (const tool of SIGN_IN_TOOLS) {
      const k = `${acc[tool].own ? acc.id : ''}|${tool}`;
      const c = aggCost(tools[tool], days);
      const o = out.get(k) ?? { usd: 0, unpriced: 0 };
      o.usd += c.usd;
      o.unpriced += c.unpriced;
      out.set(k, o);
    }
  }
  return out;
}

let costs = new Map<string, Cost>();

function planLine(acc: Account, tool: SignInTool): string {
  const k = `${acc.id}|${tool}`;
  const price = data.F?.plans[k];
  const c = costs.get(k) ?? { usd: 0, unpriced: 0 };
  const st = data.S?.limitStats[`${tool}|${acc.id}`] ?? { hits: 0, blockedMs: 0, longestMs: 0, weeks: [] };
  const a = t.accounts;
  const parts: string[] = [];
  const edit = `<button class="linkbtn" data-plan="${esc(k)}">${price ? a.editPrice : a.enterPrice}</button>`;
  if (price) {
    const ratio = c.usd ? (c.usd / price).toLocaleString(locale(), { maximumFractionDigits: 1 }) : '';
    parts.push(`${a.plan(fmtUsd(price))} · ${a.usage30}: ${usdHtml(c)}${ratio ? ` · <b>${ratio}×</b> ${a.value}` : ''} · ${edit}`);
  } else {
    parts.push(`${a.worth30} ${usdHtml(c)} · ${edit}`);
  }
  parts.push(
    st.hits ? `<span class="warn">${a.reached(st.hits, durTxt(st.blockedMs))}</span>` : `<span class="subtle">${a.neverBlocked}</span>`,
  );
  const weeks = st.weeks.map((w) => Math.round(w.pct));
  if (weeks.length && ui.tech) {
    parts.push(`<span class="subtle" title="${esc(a.peaksTitle)}">${a.peaks}: ${weeks.map(pct).join(' · ')}</span>`);
  }
  const verdict = st.hits >= 3 ? a.tipShort : !st.hits && weeks.length >= 3 && Math.max(...weeks) < 50 ? a.tipLower : '';
  return `<div class="pline">${parts.join(' · ')}${verdict ? `<div class="verdict">${verdict}</div>` : ''}</div>`;
}

function toolBox(acc: Account, tool: SignInTool, normalName: string): string {
  const info = acc[tool];
  const a = t.accounts;
  const label = `<span class="tl"><span class="dot" style="background:var(--${tool})"></span>${NAMES[tool]}</span>`;
  if (!info.own) {
    return `<div class="tool-box"><div class="tline">${label}<span class="muted">${esc(a.sharesSignIn(normalName))}</span></div></div>`;
  }
  if (!info.signedIn) {
    return `<div class="tool-box"><div class="tline">${label}<span class="tinfo"><span class="pill bad">${t.common.notConnected}</span><span class="muted">${a.pressConnect(NAMES[tool])}</span></span></div></div>`;
  }
  const staleAuth =
    info.authAgeDays != null && info.authAgeDays >= (data.S?.staleDays ?? 30)
      ? `<span class="warn" title="${esc(a.authAgeTitle)}">${a.authAge(info.authAgeDays)}</span>`
      : '';
  return `<div class="tool-box">
      <div class="tline">${label}<span class="tinfo">
        <span class="pill ok">${a.connected}</span>
        <span title="${esc(info.email)}">${esc(info.email)}</span>
        ${info.plan ? `<span class="chip">${esc(info.plan)}</span>` : ''}
        <span class="tl-lim">${limitsLine(info)}</span>
        ${staleAuth}
      </span></div>
      ${planLine(acc, tool)}
    </div>`;
}

/** Options of the per-tool sign-in picker (also used by the "New account" dialog). */
export const signInOptions = (normalName: string): PickOption[] => [
  { v: 'own', label: t.accounts.ownSignIn, hint: t.accounts.ownSignInHint },
  { v: 'normal', label: t.accounts.shareWith(normalName), hint: t.accounts.shareHint },
];

function accountCard(acc: Account, normalName: string): string {
  const a = t.accounts;
  const color = acc.normal ? 'var(--axis)' : (data.F?.profiles.find((p) => p.id === acc.id)?.color ?? 'var(--axis)');
  const id = esc(acc.id);
  const tools = acc.normal
    ? ''
    : `<div class="atools">
      <span class="atl">${a.perTool}</span>
      ${SIGN_IN_TOOLS.map((tool) =>
        pickerHtml({
          value: acc[tool].own ? 'own' : 'normal',
          tag: NAMES[tool],
          attrs: `data-a-tools="${id}" data-a-tool="${tool}"`,
          options: signInOptions(normalName),
        }),
      ).join('')}
    </div>`;
  const login = needsLogin(acc)
    ? `<button class="btn small primary" data-a-login="${id}" title="${esc(a.loginTitle)}">${a.connect}</button>`
    : `<button class="btn small" data-a-login="${id}" title="${esc(a.renewTitle)}">${a.renew}</button>`;
  return `<article class="acard" style="--c:${color}">
      <div class="ahead">
        <b>${esc(acc.name)}</b>
        ${acc.normal ? `<span class="pill neutral">${a.main}</span>` : ''}
        <div class="act">
          ${login}
          <button class="icon-btn" title="${esc(a.rename)}" data-a-rename="${id}">✎</button>
          ${acc.normal ? '' : `<button class="icon-btn danger" title="${esc(a.removeTitle)}" data-a-remove="${id}">✕</button>`}
        </div>
      </div>
      ${toolBox(acc, 'claude', normalName)}
      ${toolBox(acc, 'codex', normalName)}
      ${tools}
    </article>`;
}

export function render(): void {
  const S = data.S;
  if (!S) return;
  const a = t.accounts;
  const g = S.providers.gemini;
  const ga = g.profiles[0];
  const normalName = S.accounts[0]?.name ?? '';
  costs = placeCosts();

  const pending = S.accounts.filter(needsLogin).length;
  const badge = document.querySelector('#badgeAccounts');
  if (badge) badge.textContent = pending ? String(pending) : '';

  $('#acctList').innerHTML = S.accounts.map((acc) => accountCard(acc, normalName)).join('');

  const who = ga
    ? `<b>${esc(ga.email ?? a.activeAccount)}</b>${ga.plan ? ` <span class="chip">${esc(ga.plan)}</span>` : ''}`
    : `<span class="muted">${esc(g.liveError ?? a.openAntigravity)}</span>`;
  $('#acctGemini').innerHTML = `<div class="panel-head">
        <div class="panel-title"><span class="dot" style="background:var(--gemini)"></span><h2>Gemini (Antigravity)</h2></div>
        ${ga ? `<span class="pill ok">${a.detected}</span>` : `<span class="pill neutral">${a.inactive}</span>`}
      </div>
      <div class="tool-box">
        <div class="tline">
          <span class="tinfo">${who}</span>
        </div>
      </div>
      <p class="note" style="margin-top:12px">${a.geminiNote}</p>`;
}
