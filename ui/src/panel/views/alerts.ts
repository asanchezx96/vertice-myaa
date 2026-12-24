// Panel: Centralized Alerts view (high limits, long conversations, session issues, project/read warnings).
import type { LimitWindow, SessionView } from '../../lib/api';
import { baseName, cssVar, esc, fmt, pct, rel, time } from '../../lib/format';
import { t } from '../../lib/i18n';
import { fmtUsd, price } from '../../lib/pricing';
import { $, CARD_ORDER, NAMES, data, type Tool } from '../state';
import { isWeekly, sessionTitle } from './summary';

const HEAVY_TOK = 150000;
const HEAVY_WITHIN = 6 * 3600e3;

interface LimitAlert {
  tool: Tool;
  who: string;
  label: string;
  pct: number;
  eta: number | null;
  resetsAt: number | null;
}

interface HeavyRow {
  sn: SessionView;
  model: string;
  ctx: number;
  warm: number | null;
  cold: number | null;
}

interface SessionAlert {
  tool: 'claude' | 'codex';
  account: string;
  text: string;
  severity: 'warn' | 'bad';
}

interface OtherAlert {
  title: string;
  detail: string;
  view?: 'folders' | 'settings';
}

function windowLbl(w: LimitWindow): string {
  return w.minutes === 300 ? t.summary.window5h : isWeekly(w) ? t.summary.weeklyLimit : w.label.replace(/^Gemini\s+[\d.]+\s+/, '');
}

function collect() {
  const S = data.S;
  const F = data.F;
  const now = Date.now();

  const limits: LimitAlert[] = [];
  const sessions: SessionAlert[] = [];
  const others: OtherAlert[] = [];

  if (S) {
    // 1. High limits (>= 80% or projected ETA before reset)
    for (const tool of CARD_ORDER) {
      for (const p of S.providers[tool].profiles) {
        for (const w of p.live.windows) {
          const hitEta = !!(w.eta && w.eta > now);
          if (w.pct >= 80 || hitEta) {
            limits.push({
              tool,
              who: (tool === 'gemini' ? p.email : p.label) ?? '',
              label: windowLbl(w),
              pct: w.pct,
              eta: hitEta ? (w.eta ?? null) : null,
              resetsAt: w.resetsAt ?? null,
            });
          }
        }
      }
    }
    limits.sort((a, b) => b.pct - a.pct);

    // 2. Accounts & sessions (not connected, stale auth, warnings)
    for (const acc of S.accounts) {
      for (const tool of ['claude', 'codex'] as const) {
        const info = acc[tool];
        if (info.warning) {
          sessions.push({ tool, account: acc.name, text: info.warning, severity: 'bad' });
        } else if (info.own && !info.signedIn) {
          sessions.push({ tool, account: acc.name, text: t.common.notConnected, severity: 'warn' });
        } else if (info.own && info.planUnused) {
          sessions.push({ tool, account: acc.name, text: t.accounts.planUnused(info.plan, info.signIn === 'cloud'), severity: 'bad' });
        } else if (info.own && info.signedIn && info.authAgeDays != null && info.authAgeDays >= (S.staleDays || 30)) {
          sessions.push({ tool, account: acc.name, text: t.accounts.authAge(info.authAgeDays), severity: 'warn' });
        }
      }
    }

    // 3. Usage read errors
    for (const tool of CARD_ORDER) {
      const err = S.usageErrors[tool];
      if (err) others.push({ title: NAMES[tool], detail: err, view: 'settings' });
    }
  }

  // 4. Heavy / very long conversations
  const heavy: HeavyRow[] = (S?.usage?.sessions ?? [])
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
    .slice(0, 10);

  // 5. Project issues (missing folder or removed account)
  for (const e of F?.entries ?? []) {
    if (!e.exists) others.push({ title: e.name, detail: `${t.folders.notFound} (${e.path})`, view: 'folders' });
    else if (e.missing) others.push({ title: e.name, detail: t.folders.accountRemoved, view: 'folders' });
  }

  const total = limits.length + heavy.length + sessions.length + others.length;
  return { limits, heavy, sessions, others, total };
}

export function updateBadge(): void {
  const badge = document.querySelector('#badgeAlerts');
  if (!badge) return;
  const { total } = collect();
  badge.textContent = total ? String(total) : '';
}

export function render(): void {
  const el = $('#alertsBody');
  const a = t.alerts;
  const { limits, heavy, sessions, others, total } = collect();
  updateBadge();

  if (!total) {
    el.innerHTML = `<div class="panel empty-state">
      <div class="empty-ico">✓</div>
      <b>${a.emptyTitle}</b>
      <span class="muted">${a.emptyText}</span>
    </div>`;
    return;
  }

  const sections: string[] = [];

  if (limits.length) {
    sections.push(`<div class="panel">
      <div class="panel-head">
        <div><h2>⚠ ${a.limitsTitle}</h2><p class="panel-sub">${a.limitsSub}</p></div>
        <span class="pill bad">${limits.length}</span>
      </div>
      <div class="alert-items">${limits
        .map(
          (l) => `<div class="alert-row">
            <span class="dot" style="background:${cssVar(l.tool)}"></span>
            <div class="alert-main">
              <b>${NAMES[l.tool]}${l.who ? ` · ${esc(l.who)}` : ''}</b>
              <span class="muted">${esc(l.label)}${l.resetsAt ? ` · ${esc(t.summary.resets(rel(l.resetsAt)))}` : ''}</span>
            </div>
            ${l.eta ? `<span class="pill bad">100 % ${rel(l.eta)} (${time(l.eta)})</span>` : ''}
            <span class="pill ${l.pct >= 90 ? 'bad' : 'mid'}">${pct(Math.round(l.pct))}</span>
          </div>`,
        )
        .join('')}</div>
    </div>`);
  }

  if (heavy.length) {
    const h = t.summary.heavy;
    sections.push(`<div class="panel">
      <div class="panel-head">
        <div><h2>💡 ${h.title(heavy.length)}</h2><p class="panel-sub">${h.sub}</p></div>
        <span class="pill mid">${heavy.length}</span>
      </div>
      <div class="table-wrap"><table class="stable">
        <thead><tr><th>${t.common.conversation}</th><th>${t.common.project}</th><th>${t.common.tool}</th><th title="${esc(h.contextTitle)}">${h.context}</th><th title="${esc(t.help.cost)}">${h.perMessage} ≈</th></tr></thead>
        <tbody>${heavy
          .map((r) => {
            const title = sessionTitle(r.sn);
            const tool = r.sn.tool as Tool;
            return `<tr>
              <td class="stitle" title="${esc(title)}">${title ? esc(title) : `<span class="muted">${t.common.untitled}</span>`}</td>
              <td title="${esc(r.sn.cwd)}">${esc(r.sn.cwd ? baseName(r.sn.cwd) : '—')}</td>
              <td><span class="dot" style="background:${cssVar(tool)}"></span>${NAMES[tool]} <span class="muted">· ${esc(r.model)}</span></td>
              <td><b>${fmt(r.ctx)}</b></td>
              <td>${
                r.warm == null
                  ? '<span class="muted">—</span>'
                  : `<span class="usd">${fmtUsd(r.warm)}</span> <span class="muted tech-only" title="${esc(h.cacheExpires)}">· ${fmtUsd(r.cold)} ${h.withoutCache}</span>`
              }</td>
            </tr>`;
          })
          .join('')}</tbody>
      </table></div>
      <div class="callout compact-callout" style="margin-top:10px"><span>✨</span><span>${h.tip}</span></div>
    </div>`);
  }

  if (sessions.length) {
    sections.push(`<div class="panel">
      <div class="panel-head">
        <div><h2>🔑 ${a.sessionsTitle}</h2><p class="panel-sub">${a.sessionsSub}</p></div>
        <button class="btn small" data-view="accounts">${a.goAccounts} ›</button>
      </div>
      <div class="alert-items">${sessions
        .map(
          (s) => `<div class="alert-row">
            <span class="dot" style="background:${cssVar(s.tool)}"></span>
            <div class="alert-main">
              <b>${esc(s.account)} · ${NAMES[s.tool]}</b>
              <span class="muted">${esc(s.text)}</span>
            </div>
            <span class="pill ${s.severity === 'bad' ? 'bad' : 'mid'}">${s.severity === 'bad' ? '!' : '⚠'}</span>
          </div>`,
        )
        .join('')}</div>
    </div>`);
  }

  if (others.length) {
    sections.push(`<div class="panel">
      <div class="panel-head">
        <div><h2>📁 ${a.otherTitle}</h2><p class="panel-sub">${a.otherSub}</p></div>
      </div>
      <div class="alert-items">${others
        .map(
          (o) => `<div class="alert-row">
            <div class="alert-main">
              <b>${esc(o.title)}</b>
              <span class="muted">${esc(o.detail)}</span>
            </div>
            ${o.view ? `<button class="btn small" data-view="${o.view}">${o.view === 'folders' ? a.goProjects : t.views.settings.title} ›</button>` : ''}
          </div>`,
        )
        .join('')}</div>
    </div>`);
  }

  el.innerHTML = sections.join('');
}
