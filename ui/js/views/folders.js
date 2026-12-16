'use strict';
// ==========================================================================
// Vértice — Projects view (mine + detected)
// ==========================================================================

window.Vertice.views.folders = (() => {
  const V = window.Vertice;
  const fFolded = new Set(JSON.parse(localStorage.getItem('ffold') || '[]'));
  const sgHidden = new Set(JSON.parse(localStorage.getItem('sgHide') || '[]'));

  function fPicker(selected, extra) {
    const F = V.data.F;
    const opts = F.profiles.map((p) => ({
      v: p.id,
      label: p.name,
      hint: p.id
        ? L(`Own ${[p.claude && 'Claude', p.codex && 'Codex'].filter(Boolean).join(' and ')}`, `${[p.claude && 'Claude', p.codex && 'Codex'].filter(Boolean).join(' y ')} propios`)
        : L('Main VS Code account', 'Cuenta principal de VS Code'),
      color: p.color || 'var(--axis)',
    }));
    if (selected && !opts.some((o) => o.v === selected)) {
      opts.push({ v: selected, label: L('Removed account', 'Cuenta eliminada'), disabled: true, color: 'var(--critical)' });
    }
    return Picker.html({ value: selected, tag: L('Account', 'Cuenta'), options: opts, ...extra });
  }

  function fAccount(e) {
    const F = V.data.F;
    const p = F.profiles.find((x) => x.id === e.profile);
    const name = p ? p.name : L('Removed account', 'Cuenta eliminada');
    const color = p ? (p.color || 'var(--axis)') : 'var(--critical)';
    return `<button type="button" class="pick-btn facct" data-f-change="${V.esc(e.path)}" title="${L('Account of this project. Click to change it.', 'Cuenta asignada a este proyecto. Haz clic para cambiarla.')}">
      <span class="pick-tag">${L('Account', 'Cuenta')}</span><span class="dot" style="background:${color}"></span><span class="pick-cur">${V.esc(name)}</span><span class="facct-lock">${L('change', 'cambiar')}</span>
    </button>`;
  }

  function memoryHtml(e) {
    const m = V.data.MEM[e.path], S = V.data.S;
    if (!m || !S || !S.usage) return '';
    const tk = {
      claude: m.claude.reduce((t, f) => t + f.tokens, 0),
      codex: m.codex.reduce((t, f) => t + f.tokens, 0),
    };
    if (!tk.claude && !tk.codex) return '';
    let usd = 0, calls = 0;
    const days = V.lastDays(30);
    for (const [path, tools] of Object.entries(S.usage.projects || {})) {
      if (V.ownerOf(path) !== e) continue;
      for (const t of ['claude', 'codex']) {
        if (!tk[t] || !tools[t]) continue;
        for (const d of days) {
          for (const [model, r] of Object.entries(tools[t][d] || {})) {
            const p = window.Pricing.price(model);
            calls += r.n;
            if (p) usd += (r.n * tk[t] * p.cr) / 1e6;
          }
        }
      }
    }
    const list = [...m.claude.map((f) => `Claude · ${f.file} · ${V.fmt(f.tokens)}`), ...m.codex.map((f) => `Codex · ${f.file} · ${V.fmt(f.tokens)}`)].join('\n');
    const big = tk.claude > 10000 || tk.codex > 10000;
    const tip = L(
      `Context files loaded with every message (approx.):\n${list}\n\nLast 30 days: ${V.nf.format(calls)} calls ≈ ${window.Pricing.fmtUsd(usd)} in cache.${big ? '\nOver 10K tokens: trimming it lowers the cost of every message.' : ''}`,
      `Archivos de contexto cargados en cada mensaje (aprox.):\n${list}\n\nÚltimos 30 días: ${V.nf.format(calls)} llamadas ≈ ${window.Pricing.fmtUsd(usd)} en caché.${big ? '\nSupera los 10 mil tokens: resumirlo reduce el consumo por mensaje.' : ''}`,
    );
    return `<span class="fmem${big ? ' big' : ''}" title="${V.esc(tip)}">📄 ${V.fmt(tk.claude || tk.codex)}${tk.claude && tk.codex ? ` + ${V.fmt(tk.codex)}` : ''} tok${usd >= 0.01 ? ` · ≈ ${window.Pricing.fmtUsd(usd)}${L('/month', '/mes')}` : ''}</span>`;
  }

  function folderUsage() {
    const out = new Map();
    for (const r of V.projectRows(V.lastDays(30))) {
      const e = V.ownerOf(r.path);
      if (!e) continue;
      const t = out.get(e.path) || { tok: 0, usd: 0, unpriced: 0 };
      t.tok += r.tok; t.usd += r.usd; t.unpriced += r.unpriced;
      out.set(e.path, t);
    }
    return out;
  }

  function fRow(e, use) {
    const u = use && use.get(e.path);
    const usage = u ? `<span class="fuse" title="${L('Activity of the last 30 days (Claude + Codex)', 'Actividad de los últimos 30 días (Claude + Codex)')}">${V.fmt(u.tok)} tok · ${V.usdHtml(u)}</span>` : '';
    const g = V.data.GIT[e.path];
    const git = g && V.ui.tech
      ? `<span class="fgit${g.changes || g.ahead ? ' dirty' : ''}" title="${L('Branch', 'Rama')} ${V.esc(g.branch)}${g.changes ? ` · ${L(`${g.changes} changed files`, `${g.changes} archivos modificados`)}` : ` · ${L('no changes', 'sin cambios')}`}${g.ahead ? ` · ${L(`${g.ahead} commits to push`, `${g.ahead} commits pendientes de subir`)}` : ''}${g.behind ? ` · ${L(`${g.behind} commits to pull`, `${g.behind} commits por bajar`)}` : ''}">⎇ ${V.esc(g.branch)}${g.changes ? ` · ${g.changes}` : ''}${g.ahead ? ` ↑${g.ahead}` : ''}${g.behind ? ` ↓${g.behind}` : ''}</span>` : '';
    const warn = [];
    if (!e.exists) warn.push(L('folder not found', 'carpeta no encontrada'));
    if (e.missing) warn.push(L('account removed: choose another', 'cuenta eliminada: selecciona otra'));
    return `<div class="frow">
      <span class="fname" title="${V.esc(e.path)}">
        <span>${e.kind === 'workspace' ? '🗂' : '📁'}</span>
        <b>${V.esc(e.name)}</b>
        ${warn.length ? `<span class="warn">${warn.join(' · ')}</span>` : ''}${git}${usage}${V.ui.tech ? memoryHtml(e) : ''}
      </span>
      <div class="facts">
        ${fAccount(e)}
        <button class="fopen" data-f-open="${V.esc(e.path)}"${e.exists && !e.missing ? '' : ' disabled'}>
          <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M6 3h7v7M13 3 4 12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>${L('Open', 'Abrir')}
        </button>
      </div>
      <button class="icon-btn danger" title="${L('Remove from the list (no file is deleted)', 'Quitar de la lista (no elimina archivos del equipo)')}" data-f-del="${V.esc(e.path)}">✕</button>
    </div>`;
  }

  function fTree(entries) {
    const root = { kids: new Map() };
    for (const e of entries) {
      let n = root, acc = '';
      for (const seg of e.path.split(/[\\/]/).filter(Boolean)) {
        acc = acc ? `${acc}\\${seg}` : seg;
        const k = seg.toLowerCase();
        if (!n.kids.has(k)) n.kids.set(k, { name: seg, path: acc, kids: new Map() });
        n = n.kids.get(k);
      }
      n.entry = e;
    }
    const shape = (n) => {
      let cur = n, name = n.name;
      while (!cur.entry && cur.kids.size === 1) {
        const only = [...cur.kids.values()][0];
        if (only.entry && !only.kids.size) break;
        cur = only; name += `\\${cur.name}`;
      }
      const kids = [...cur.kids.values()].map(shape)
        .sort((a, b) => (!!a.entry - !!b.entry) || a.name.localeCompare(b.name, V.locale(), { sensitivity: 'base' }));
      return { name, path: cur.path, entry: cur.entry, kids, count: (cur.entry ? 1 : 0) + kids.reduce((t, k) => t + k.count, 0) };
    };
    return [...root.kids.values()].map(shape);
  }

  function fNode(n, use) {
    const kids = n.kids.length ? `<div class="fkids">${n.kids.map((k) => fNode(k, use)).join('')}</div>` : '';
    if (n.entry) return fRow(n.entry, use) + kids;
    const shut = !V.ui.folderQuery && fFolded.has(n.path);
    return `<div class="fgroup${shut ? ' shut' : ''}">
      <button class="fghead" data-f-fold="${V.esc(n.path)}" aria-expanded="${!shut}" title="${V.esc(n.path)}">
        <span class="fcaret" aria-hidden="true"></span><span>${shut ? '📁' : '📂'}</span><b>${V.esc(n.name)}</b><span class="fcount">${n.count}</span>
      </button>${kids}
    </div>`;
  }

  function render() {
    const F = V.data.F;
    if (!F) return;
    const use = V.data.S ? folderUsage() : null;
    const q = (V.ui.folderQuery || '').trim().toLowerCase();
    const list = q
      ? F.entries.filter((e) => e.name.toLowerCase().includes(q) || e.path.toLowerCase().includes(q))
      : F.entries;

    const sugg = (V.data.SG || []).filter((x) => !sgHidden.has(x.path));
    const tabMine = V.$('#tabMineCount'), tabSugg = V.$('#tabSuggCount'), sideBadge = V.$('#badgeFolders');
    if (tabMine) tabMine.textContent = String(F.entries.length);
    if (tabSugg) tabSugg.textContent = String(sugg.length);
    if (sideBadge) sideBadge.textContent = sugg.length ? String(sugg.length) : '';

    // Preserve search input focus if user is typing
    const activeSearch = document.activeElement && document.activeElement.id === 'folderSearch';
    const selStart = activeSearch ? document.activeElement.selectionStart : null;

    V.$('#fgroups').innerHTML = `<div class="f-toolbar" style="margin-bottom:14px">
        <button class="btn primary" data-f-add="folder">${L('+ Add folder', '+ Agregar carpeta')}</button>
        <button class="btn" data-f-add="workspace" title="${L('A .code-workspace file that groups several folders', 'Archivo .code-workspace que agrupa varias carpetas')}">+ Workspace</button>
        ${F.entries.length ? `<input id="folderSearch" class="f-search" type="search" placeholder="${L('Filter projects…', 'Filtrar proyectos…')}" value="${V.esc(V.ui.folderQuery)}" aria-label="${L('Filter projects', 'Filtrar proyectos')}">` : ''}
        ${F.entries.length ? `<button class="btn small" style="margin-left:auto" data-f-reopen title="${L('If VS Code restored windows without their account, reopens them with the right sign-in.', 'Si VS Code restauró ventanas sin su cuenta asignada, las reabre con la sesión correcta.')}">${L('⟳ Sync windows', '⟳ Sincronizar ventanas')}</button>` : ''}
      </div>`
      + (F.entries.length
        ? (list.length
          ? `<div class="ftree">${fTree(list).map((n) => fNode(n, use)).join('')}</div>`
          : `<div class="empty-state"><div class="empty-ico">🔍</div><b>${L('No matches', 'Sin coincidencias')}</b><span class="muted">${L('No project matches your search.', 'No hay proyectos que coincidan con tu búsqueda.')}</span></div>`)
        : `<div class="empty-state">
            <div class="empty-ico">📁</div>
            <b>${L('No linked projects yet', 'Aún no tienes proyectos vinculados')}</b>
            <span class="muted">${L(
              'Add a work folder and choose the account it opens with. From then on, one click opens it in VS Code with that sign-in.',
              'Agrega una carpeta de trabajo y elige con qué cuenta se abrirá. A partir de ahí, un solo clic la abrirá en VS Code con esa sesión.',
            )}</span>
            <button class="btn primary" style="margin-top:6px" data-f-add="folder">${L('+ Add your first project', '+ Agregar primer proyecto')}</button>
          </div>`)
      + (F.entries.length ? `<div class="callout" style="margin-top:14px">
          <span>💡</span>
          <span>${L(
            'You can also open your projects without coming here: right-click any folder → <b>Open in VS Code with its account</b>, or press <kbd>Ctrl+Alt+P</kbd> from any window.',
            'También puedes abrir tus proyectos sin entrar aquí: haz clic derecho en cualquier carpeta → <b>Abrir en VS Code con su cuenta</b>, o pulsa <kbd>Ctrl+Alt+P</kbd> desde cualquier ventana.',
          )}</span>
        </div>` : '');

    if (activeSearch) {
      const inp = V.$('#folderSearch');
      if (inp) { inp.focus(); if (selStart != null) inp.setSelectionRange(selStart, selStart); }
    }

    // Sub-tab: Detected
    V.$('#fsuggest').innerHTML = sugg.length
      ? `<div class="panel-head">
          <div><h2>${L('Recently detected projects', 'Proyectos detectados recientemente')}</h2><p class="panel-sub">${L('Folders where you used Claude Code or Codex in the last 30 days', 'Carpetas donde utilizaste Claude Code o Codex en los últimos 30 días')}</p></div>
        </div>
        <div>${sugg.map((x) => `<div class="srow">
          <span class="fname" title="${V.esc(x.path)}"><span>📁</span><b>${V.esc(x.name)}</b> <span class="ppath">${V.esc(x.path)}</span></span>
          <span class="muted fuse">${V.fmt(x.tokens)} tokens</span>
          <button class="btn small primary" data-sg-add="${V.esc(x.path)}">${L('+ Add', '+ Agregar')}</button>
          <button class="icon-btn" title="${L('Hide suggestion', 'Ocultar sugerencia')}" data-sg-hide="${V.esc(x.path)}">✕</button>
        </div>`).join('')}</div>`
      : `<div class="empty-state">
          <div class="empty-ico">✓</div>
          <b>${L('All caught up', 'Todo al día')}</b>
          <span class="muted">${L(
            'No recent folders left to add. When you work on a new project with Claude Code or Codex it shows up here.',
            'No se detectaron carpetas recientes pendientes por agregar. Cuando trabajes en un proyecto nuevo con Claude Code o Codex aparecerá aquí.',
          )}</span>
        </div>`;
  }

  function toggleFold(k) {
    if (fFolded.has(k)) fFolded.delete(k); else fFolded.add(k);
    localStorage.setItem('ffold', JSON.stringify([...fFolded]));
    render();
  }

  function hideSuggestion(path) {
    sgHidden.add(path);
    localStorage.setItem('sgHide', JSON.stringify([...sgHidden]));
    render();
  }

  return { render, fPicker, toggleFold, hideSuggestion };
})();
