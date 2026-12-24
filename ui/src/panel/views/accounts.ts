// Panel: Accounts (Claude, Codex, and Gemini cleanly separated into their own tabs).
import type { Account, LimitWindow, ToolInfo } from '../../lib/api';
import { durTxt, esc, lastDays, pct } from '../../lib/format';
import { locale, t } from '../../lib/i18n';
import { aggCost, fmtUsd, type Cost } from '../../lib/pricing';
import { pickerHtml, type PickOption } from '../../lib/picker';
import { $, NAMES, data, needsLogin, ownerOf, paysPerUse, stale, ui, usdHtml } from '../state';
import { isWeekly } from './summary';

type SignInTool = 'claude' | 'codex';
const SIGN_IN_TOOLS: SignInTool[] = ['claude', 'codex'];

/** Label of a limit window: by its length, so it does not depend on the backend's wording. */
export const windowLabel = (w: LimitWindow): string =>
  w.minutes === 300 ? t.accounts.fiveHours : isWeekly(w) ? t.accounts.weekly : w.label;

function limitsLine(info: ToolInfo): string {
  const ws = info.windows
    .slice(0, 2)
    .map((w) => `<span>${esc(windowLabel(w))}: <b>${pct(Math.round(w.pct))}</b></span>`)
    .join('');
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
  return `<div class="pline">${parts.map((p) => `<span>${p}</span>`).join('')}${verdict ? `<span class="verdict">${verdict}</span>` : ''}</div>`;
}

/** With an API key or a cloud provider: no limits and no plan, only what it has spent. */
export function perUse(acc: Account, tool: SignInTool): string {
  const a = t.accounts;
  const info = acc[tool];
  const cost = usdHtml(costs.get(`${acc.id}|${tool}`) ?? { usd: 0, unpriced: 0 });
  const note = info.signIn === 'key' ? a.keyNote : info.signIn === 'cloud' ? a.cloudNote : a.otherNote;
  const cloud = info.signIn === 'cloud';
  const key = tool === 'claude' && info.signIn === 'key' ? data.S?.windowsKey : null;
  const file = tool === 'claude' && info.signIn === 'key' && !key;
  const inWindows = key ? a.keyInWindows(esc(key)) : '';
  const howTo = cloud ? '' : inWindows || a.keyInFile;
  const unused = info.planUnused
    ? `<div class="callout warn-box compact-callout"><span>⚠</span><span>${esc(a.planUnused(info.plan, cloud))} ${howTo}</span></div>`
    : '';
  return `${unused}<div class="tb-limits"><span class="subtle">${note}${info.planUnused || !inWindows ? '' : ` ${inWindows}`}</span></div>
      <div class="pline"><span>${cost} ${a.last30}</span>${key ? `<span><button class="linkbtn" data-fix="windows-vars">${a.openVars}</button></span>` : ''}${
        file ? `<span><button class="linkbtn" data-a-key-file="${esc(acc.id)}">${a.openKeyFile}</button></span>` : ''
      }</div>`;
}

/** Options of the per-tool sign-in picker (also used by the "New account" dialog). */
export const signInOptions = (normalName: string): PickOption[] => [
  { v: 'own', label: t.accounts.ownSignIn, hint: t.accounts.ownSignInHint },
  { v: 'normal', label: t.accounts.shareWith(normalName), hint: t.accounts.shareHint },
];

function toolAccountCard(acc: Account, tool: SignInTool, normalName: string): string {
  const a = t.accounts;
  const info = acc[tool];
  const color = acc.normal ? 'var(--axis)' : (data.F?.profiles.find((p) => p.id === acc.id)?.color ?? 'var(--axis)');
  const id = esc(acc.id);
  const needs = info.own && !info.signedIn;

  const statusPill = !info.own
    ? `<span class="pill neutral">${esc(a.sharesSignIn(normalName))}</span>`
    : info.signedIn
      ? `<span class="pill ok">${info.signIn === 'key' ? t.common.apiKey : info.signIn === 'cloud' ? t.common.cloud : a.connected}</span>`
      : `<span class="pill bad">${t.common.notConnected}</span>`;

  const loginBtn =
    // A key of Claude Code is changed in its file or in Windows; the one of Codex, in its panel.
    info.own && (tool === 'codex' || !paysPerUse(info))
      ? needs
        ? `<button class="btn small primary" data-a-login="${id}" title="${esc(a.loginTitle)}">${a.connect}</button>`
        : `<button class="btn small" data-a-login="${id}" title="${esc(a.renewTitle)}">${a.renew}</button>`
      : '';

  const modePicker = acc.normal
    ? ''
    : pickerHtml({
        value: info.own ? 'own' : 'normal',
        tag: NAMES[tool],
        attrs: `data-a-tools="${id}" data-a-tool="${tool}"`,
        options: signInOptions(normalName),
      });

  let body: string;
  if (!info.own) {
    body = `<div class="tb-meta">${esc(a.sharesSignIn(normalName))}</div>`;
  } else if (!info.signedIn) {
    body = `<div class="tb-meta">${a.pressConnect(NAMES[tool])}</div>
      <div class="tb-limits">${tool === 'claude' ? `<button class="linkbtn" data-a-key="${id}">${a.useKey}</button>` : `<span class="subtle">${a.useKeyCodex}</span>`}</div>`;
  } else if (info.signIn !== 'plan') {
    body = perUse(acc, tool);
  } else {
    const staleAuth =
      info.authAgeDays != null && info.authAgeDays >= (data.S?.staleDays ?? 30)
        ? `<div class="warn" style="font-size:11.5px" title="${esc(a.authAgeTitle)}">${a.authAge(info.authAgeDays)}</div>`
        : '';
    body = `<div class="tb-meta">
        <span title="${esc(info.email)}">${esc(info.email)}</span>
        ${info.plan ? `<span class="chip">${esc(info.plan)}</span>` : ''}
      </div>
      <div class="tb-limits">${limitsLine(info)}</div>
      ${staleAuth}
      ${planLine(acc, tool)}`;
  }

  return `<article class="acard" style="--c:${color}">
      <div class="ahead">
        <b>${esc(acc.name)}</b>
        ${acc.normal ? `<span class="pill neutral">${a.main}</span>` : ''}
        ${statusPill}
        <div class="act">
          ${loginBtn}
          <button class="icon-btn" title="${esc(a.rename)}" data-a-rename="${id}">✎</button>
          ${acc.normal ? '' : `<button class="icon-btn danger" title="${esc(a.removeTitle)}" data-a-remove="${id}">✕</button>`}
        </div>
      </div>
      <div class="tool-box">${body}</div>
      ${modePicker ? `<div class="acard-foot"><span>${a.perTool}</span>${modePicker}</div>` : ''}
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

  $('#acctClaude').innerHTML = S.accounts.map((acc) => toolAccountCard(acc, 'claude', normalName)).join('');
  $('#acctCodex').innerHTML = S.accounts.map((acc) => toolAccountCard(acc, 'codex', normalName)).join('');

  const who = ga
    ? `<b>${esc(ga.email ?? a.activeAccount)}</b>${ga.plan ? ` <span class="chip">${esc(ga.plan)}</span>` : ''}`
    : `<span class="muted">${esc(g.liveError ?? a.openAntigravity)}</span>`;
  $('#acctGemini').innerHTML = `<div class="panel-head">
        <div class="panel-title"><span class="dot" style="background:var(--gemini)"></span><h2>Gemini (Antigravity)</h2></div>
        ${ga ? `<span class="pill ok">${a.detected}</span>` : `<span class="pill neutral">${a.inactive}</span>`}
      </div>
      <div class="tool-box">
        <div class="tb-meta">${who}</div>
      </div>
      <p class="note" style="margin-top:10px">${a.geminiNote}</p>`;
}
