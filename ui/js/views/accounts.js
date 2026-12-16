'use strict';
// ==========================================================================
// Vértice — Accounts view
// ==========================================================================

window.Vertice.views.accounts = (() => {
  const V = window.Vertice;

  // Label of a limit window: by its length, so it does not depend on the backend's wording.
  const windowLabel = (w) => (w.minutes === 300 ? L('5 hours', '5 horas') : w.minutes === 10080 && ['seven_day', 'secondary'].includes(w.key) ? L('Weekly', 'Semanal') : w.label);

  function limitsLine(t) {
    const ws = (t.windows || []).slice(0, 2).map((w) => `${V.esc(windowLabel(w))}: <b>${V.pct(Math.round(w.pct))}</b>`).join(' · ');
    if (!ws && t.warning) return `<span class="warn">${V.esc(t.warning)}</span>`;
    return ws ? `${ws} ${V.stale({ fetchedAt: t.fetchedAt })}` : `<span class="subtle">${L('No limit readings yet', 'Sin lecturas de límite aún')}</span>`;
  }

  function placeCosts() {
    const S = V.data.S, out = {}, days = V.lastDays(30);
    for (const [path, tools] of Object.entries((S.usage && S.usage.projects) || {})) {
      const e = V.ownerOf(path);
      const acc = S.accounts.find((a) => a.id === (e ? e.profile : '')) || S.accounts[0];
      for (const t of ['claude', 'codex']) {
        const k = `${acc[t].own ? acc.id : ''}|${t}`, c = window.Pricing.aggCost(tools[t], days);
        const o = out[k] || (out[k] = { usd: 0, unpriced: 0 });
        o.usd += c.usd; o.unpriced += c.unpriced;
      }
    }
    return out;
  }

  function planLine(acc, tool) {
    const S = V.data.S, F = V.data.F;
    const k = `${acc.id}|${tool}`, price = F && F.plans ? F.plans[k] : null;
    const c = (V.ui.placeCosts || {})[k] || { usd: 0, unpriced: 0 };
    const st = (S.limitStats || {})[`${tool}|${acc.id}`] || { hits: 0, blockedMs: 0, weeks: [] };
    const parts = [];
    const edit = `<button class="linkbtn" data-plan="${V.esc(k)}">${price ? L('edit price', 'editar precio') : L('enter plan price', 'indicar costo del plan')}</button>`;
    if (price) {
      const ratio = c.usd ? (c.usd / price).toLocaleString(V.locale(), { maximumFractionDigits: 1 }) : '';
      parts.push(`Plan <b>${window.Pricing.fmtUsd(price)}</b>${L('/month', '/mes')} · ${L('usage (30 d)', 'uso (30 d)')}: ${V.usdHtml(c)}${ratio ? ` · <b>${ratio}×</b> ${L('value', 'de aprovechamiento')}` : ''} · ${edit}`);
    } else {
      parts.push(`${L('30-day usage worth', 'Uso de 30 días valorado en')} ${V.usdHtml(c)} · ${edit}`);
    }
    parts.push(st.hits
      ? `<span class="warn">${L(
        `reached 100% ${st.hits === 1 ? 'once' : `${st.hits} times`} in 30 days (${V.durTxt(st.blockedMs)} blocked)`,
        `alcanzó el 100 % ${st.hits === 1 ? '1 vez' : `${st.hits} veces`} en 30 días (${V.durTxt(st.blockedMs)} en pausa)`,
      )}</span>`
      : `<span class="subtle">${L('never blocked by a limit in 30 days', 'sin bloqueos por límite en 30 días')}</span>`);
    const weeks = (st.weeks || []).map((w) => Math.round(w.pct));
    if (weeks.length && V.ui.tech) {
      parts.push(`<span class="subtle" title="${L('Highest weekly peak of the last weeks', 'Pico semanal más alto de las últimas semanas')}">${L('weekly peaks', 'picos semanales')}: ${weeks.map(V.pct).join(' · ')}</span>`);
    }
    let verdict = '';
    if (st.hits >= 3) {
      verdict = L(
        'Tip: your current plan falls short for your usual pace; consider a higher tier to avoid pauses.',
        'Sugerencia: tu plan actual se queda corto para tu ritmo habitual; considera subir de nivel para evitar pausas.',
      );
    } else if (!st.hits && weeks.length >= 3 && Math.max(...weeks) < 50) {
      verdict = L(
        'Tip: your usage stayed below 50% a week; a lower plan might be enough.',
        'Sugerencia: tu uso se ha mantenido por debajo del 50 % semanal; un plan inferior podría ser suficiente.',
      );
    }
    return `<div class="pline">${parts.join(' · ')}${verdict ? `<div class="verdict">${verdict}</div>` : ''}</div>`;
  }

  function toolBox(acc, tool) {
    const S = V.data.S, t = acc[tool], normalName = V.esc(S.accounts[0].name);
    const label = `<span class="tl"><span class="dot" style="background:var(--${tool})"></span>${V.NAMES[tool]}</span>`;
    if (!t.own) {
      return `<div class="tool-box"><div class="tline">${label}<span class="muted">${L(`Shares the sign-in of "${normalName}"`, `Comparte la sesión de «${normalName}»`)}</span></div></div>`;
    }
    if (!t.signedIn) {
      return `<div class="tool-box"><div class="tline">${label}<span class="tinfo"><span class="pill bad">${L('Not connected', 'Sin conectar')}</span><span class="muted">${L(
        `Press <b>Connect</b> to open VS Code and sign in to ${V.NAMES[tool]}.`,
        `Pulsa <b>Conectar</b> para abrir VS Code e iniciar sesión en ${V.NAMES[tool]}.`,
      )}</span></span></div></div>`;
    }
    const staleAuth = t.authAgeDays != null && t.authAgeDays >= (S.staleDays || 30)
      ? `<span class="warn" title="${L('Based only on the date of the sign-in file', 'Basado únicamente en la fecha del archivo de sesión')}">${L(
        `Not renewed for ${t.authAgeDays} days: it may ask you to sign in again`,
        `Sin renovar hace ${t.authAgeDays} días: podría solicitar iniciar sesión nuevamente`,
      )}</span>` : '';
    return `<div class="tool-box">
      <div class="tline">${label}<span class="tinfo">
        <span class="pill ok">${L('Connected', 'Conectada')}</span>
        <span title="${V.esc(t.email)}">${V.esc(t.email)}</span>
        ${t.plan ? `<span class="chip">${V.esc(t.plan)}</span>` : ''}
        <span class="tl-lim">${limitsLine(t)}</span>
        ${staleAuth}
      </span></div>
      ${planLine(acc, tool)}
    </div>`;
  }

  // Options of the per-tool sign-in picker (also used by the "New account" dialog).
  const signInOptions = (normalName) => [
    { v: 'own', label: L('Own sign-in', 'Sesión independiente'), hint: L('Signs in separately, once', 'Se conecta por separado una sola vez') },
    { v: 'normal', label: L(`Share with "${normalName}"`, `Compartir con «${normalName}»`), hint: L('Uses your main VS Code sign-in', 'Utiliza tu sesión principal de VS Code') },
  ];

  function accountCard(acc) {
    const S = V.data.S, F = V.data.F;
    const color = acc.normal ? 'var(--axis)' : (F && (F.profiles.find((p) => p.id === acc.id) || {}).color) || 'var(--axis)';
    const tools = acc.normal ? '' : `<div class="atools">
      <span class="atl">${L('Sign-in per tool', 'Configuración de sesión por herramienta')}</span>
      ${['claude', 'codex'].map((t) => Picker.html({
        value: acc[t].own ? 'own' : 'normal',
        tag: V.NAMES[t],
        attrs: `data-a-tools="${V.esc(acc.id)}" data-a-tool="${t}"`,
        options: signInOptions(S.accounts[0].name),
      })).join('')}
    </div>`;

    const loginTitle = L('Opens a VS Code window with this account to sign in', 'Abre una ventana de VS Code con esta cuenta para iniciar sesión');
    const renewTitle = L('Opens a VS Code window with this account to renew the sign-in', 'Abre una ventana de VS Code con esta cuenta para renovar sesión');
    return `<article class="acard" style="--c:${color}">
      <div class="ahead">
        <b>${V.esc(acc.name)}</b>
        ${acc.normal ? `<span class="pill neutral">${L('Main', 'Principal')}</span>` : ''}
        <div class="act">
          ${V.needsLogin(acc)
            ? `<button class="btn small primary" data-a-login="${V.esc(acc.id)}" title="${loginTitle}">${L('Connect ↗', 'Conectar ↗')}</button>`
            : `<button class="btn small" data-a-login="${V.esc(acc.id)}" title="${renewTitle}">${L('Renew sign-in', 'Renovar sesión')}</button>`}
          <button class="icon-btn" title="${L('Rename', 'Cambiar nombre')}" data-a-rename="${V.esc(acc.id)}">✎</button>
          ${acc.normal ? '' : `<button class="icon-btn danger" title="${L('Remove the account from the list', 'Eliminar cuenta de la lista')}" data-a-remove="${V.esc(acc.id)}">✕</button>`}
        </div>
      </div>
      ${toolBox(acc, 'claude')}
      ${toolBox(acc, 'codex')}
      ${tools}
    </article>`;
  }

  function render() {
    const S = V.data.S;
    const g = S.providers.gemini, ga = g.profiles[0];
    V.ui.placeCosts = placeCosts();

    const pending = S.accounts.filter(V.needsLogin).length;
    const badge = V.$('#badgeAccounts');
    if (badge) badge.textContent = pending ? String(pending) : '';

    V.$('#acctList').innerHTML = S.accounts.map(accountCard).join('');

    V.$('#acctGemini').innerHTML = `<div class="panel-head">
        <div class="panel-title"><span class="dot" style="background:var(--gemini)"></span><h2>Gemini (Antigravity)</h2></div>
        ${ga ? `<span class="pill ok">${L('Detected', 'Detectada')}</span>` : `<span class="pill neutral">${L('Inactive', 'Inactiva')}</span>`}
      </div>
      <div class="tool-box">
        <div class="tline">
          <span class="tinfo">${ga
            ? `<b>${V.esc(ga.email || L('Active account', 'Cuenta activa'))}</b>${ga.plan ? ` <span class="chip">${V.esc(ga.plan)}</span>` : ''}`
            : `<span class="muted">${V.esc(g.liveError || L('Open Antigravity to read the available quota.', 'Abre Antigravity para leer la cuota disponible.'))}</span>`}</span>
        </div>
      </div>
      <p class="note" style="margin-top:12px">${L(
        'Gemini only uses the account signed in to Antigravity. Google\'s terms do not allow switching between several accounts.',
        'Gemini utiliza únicamente la cuenta iniciada en Antigravity. Por políticas de Google no se admite alternar entre múltiples cuentas.',
      )}</p>`;
  }

  return { render, signInOptions, windowLabel };
})();
