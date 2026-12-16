'use strict';
// ==========================================================================
// Vértice — Main controller (navigation, sub-tabs, events and IPC)
// ==========================================================================

(() => {
  const V = window.Vertice;

  function setSubtab(group, tab) {
    if (!group || !tab) return;
    // If user disables tech mode while on 'models', fall back to 'overview'
    if (group === 'usage' && tab === 'models' && !V.ui.tech) tab = 'overview';
    V.ui.subtabs[group] = tab;
    localStorage.setItem(`subtab:${group}`, tab);
    V.$$(`[data-tabgroup="${group}"] .subtab`).forEach((b) => b.classList.toggle('on', b.dataset.subtab === tab));
    V.$$(`[data-subpane^="${group}:"]`).forEach((p) => p.classList.toggle('on', p.dataset.subpane === `${group}:${tab}`));
  }

  function showView(v, goSubtab) {
    V.ui.view = V.VIEWS.includes(v) ? v : 'summary';
    localStorage.setItem('view', V.ui.view);
    V.$$('.side-btn').forEach((b) => b.classList.toggle('on', b.dataset.view === V.ui.view));
    V.$$('.view').forEach((s) => s.classList.toggle('on', s.dataset.view === V.ui.view));
    V.$('#title').textContent = V.title(V.ui.view);
    V.$('#subtitle').textContent = V.subtitle(V.ui.view);
    V.$('#range').hidden = V.$('#metric').hidden = V.ui.view !== 'usage';

    if (goSubtab && goSubtab.includes(':')) {
      const [g, t] = goSubtab.split(':');
      setSubtab(g, t);
    } else if (V.ui.subtabs[V.ui.view]) {
      setSubtab(V.ui.view, V.ui.subtabs[V.ui.view]);
    }

    if (V.ui.view !== 'settings') fReload();
    if (V.ui.view === 'folders') loadFolderExtras();
    if (V.ui.view === 'settings') V.views.settings.loadBackup();
    render();
  }

  function render() {
    const S = V.data.S;
    if (!S) return;
    V.$('#updated').textContent = S.lastScanAt
      ? `${L('Updated', 'Actualizado')} ${V.time(S.lastScanAt)}`
      : L('Reading history…', 'Leyendo historial…');
    V.$$('#langSeg button').forEach((x) => x.classList.toggle('on', x.dataset.v === window.I18n.lang));
    V.views.summary.updateSidebarStatus();
    if (V.ui.view === 'summary') V.views.summary.render();
    else if (V.ui.view === 'usage') V.views.usage.render();
    else if (V.ui.view === 'accounts') V.views.accounts.render();
    else if (V.ui.view === 'folders') V.views.folders.render();
    else if (V.ui.view === 'settings') V.views.settings.render();
  }

  async function loadFolderExtras() {
    const [sg, git, mem] = await Promise.all([
      window.api.folders.suggest().catch(() => []),
      window.api.folders.git().catch(() => ({})),
      window.api.folders.memory().catch(() => ({})),
    ]);
    V.data.SG = sg || [];
    V.data.GIT = git || {};
    V.data.MEM = mem || {};
    V.views.folders.render();
  }

  const fReload = () => window.api.folders.get().then((r) => {
    if (r.state) {
      V.data.F = r.state;
      if (V.ui.view === 'folders') V.views.folders.render();
      else if (V.ui.view === 'summary' || V.ui.view === 'accounts') render();
    }
    return r;
  });

  async function fDo(p, okMsg) {
    const r = await p;
    if (r.state) V.data.F = r.state;
    if (!r.ok) V.toast(`Error: ${r.error}`);
    else if (okMsg) V.toast(typeof okMsg === 'function' ? okMsg(r) : okMsg);
    V.views.folders.render();
    return r;
  }

  async function aDo(p, okMsg) {
    const r = await p;
    if (r.state) V.data.F = r.state;
    if (!r.ok) V.toast(`Error: ${r.error}`);
    else if (okMsg) V.toast(okMsg);
    V.data.S = await window.api.getState();
    render();
    return r;
  }

  // ---------------- Click Delegation ----------------
  document.addEventListener('click', async (e) => {
    const b = e.target.closest('button');
    if (!b) return;

    if (b.dataset.view) return showView(b.dataset.view, b.dataset.goSubtab);

    if (b.classList.contains('subtab')) {
      const group = b.closest('[data-tabgroup]')?.dataset.tabgroup;
      if (group) { setSubtab(group, b.dataset.subtab); render(); }
      return;
    }

    if (b.parentElement && b.parentElement.classList.contains('seg')) {
      b.parentElement.querySelectorAll('button').forEach((x) => x.classList.toggle('on', x === b));
      if (b.parentElement.id === 'range') V.ui.range = +b.dataset.v;
      if (b.parentElement.id === 'metric') V.ui.metric = b.dataset.v;
      if (b.parentElement.id === 'themeSeg') V.applyTheme(b.dataset.v);
      if (b.parentElement.id === 'langSeg') return setLanguage(b.dataset.v);
      return render();
    }

    if (b.id === 'refresh') {
      b.disabled = true; b.textContent = L('↻ Refreshing…', '↻ Actualizando…');
      V.data.S = await window.api.refresh();
      b.disabled = false; b.textContent = L('↻ Refresh', '↻ Actualizar');
      fReload();
      return render();
    }

    if (b.dataset.startHide !== undefined) { localStorage.setItem('startHidden', '1'); return render(); }
    if (b.dataset.expand) { V.ui.expanded[b.dataset.expand] = true; return render(); }
    if (b.dataset.projAll !== undefined) { V.ui.allProjects = true; return render(); }
    if (b.dataset.sessAll !== undefined) { V.ui.allSessions = true; return render(); }

    // Suggestions
    if (b.dataset.sgHide) return V.views.folders.hideSuggestion(b.dataset.sgHide);
    if (b.dataset.sgAdd) {
      const path = b.dataset.sgAdd;
      const name = V.esc(path.split('\\').pop());
      return V.dialog(`<h3>${L(`Add "${name}"`, `Agregar «${name}»`)}</h3>
        <p class="muted">${V.esc(path)}</p>
        <p>${L('Choose the account this project opens with:', 'Selecciona la cuenta con la que se abrirá este proyecto:')}</p>
        <div class="dlg-picks">${V.views.folders.fPicker('', { name: 'profile' })}</div>
        <div class="btns"><button class="btn" value="cancel">${L('Cancel', 'Cancelar')}</button><button class="btn primary" value="ok">${L('Add project', 'Agregar proyecto')}</button></div>`,
      async (fd) => { await fDo(window.api.folders.add([path], fd.get('profile') || ''), L('Project added', 'Proyecto agregado')); loadFolderExtras(); });
    }

    // System & diagnostics
    if (b.id === 'logView') {
      const text = await window.api.log().catch((err) => String(err));
      return V.dialog(`<h3>${L('Event log', 'Registro de eventos')}</h3><pre class="logbox">${V.esc(text || L('Nothing logged yet.', 'Sin registros todavía.'))}</pre>
        <div class="btns"><button class="btn primary" value="cancel">${L('Close', 'Cerrar')}</button></div>`);
    }
    if (b.id === 'dataDir') return window.api.openDataDir();
    if (b.id === 'diag') {
      b.disabled = true; b.textContent = L('Checking…', 'Comprobando…');
      const list = await window.api.diagnose().catch((err) => [{ level: 'error', name: L('Diagnostics', 'Diagnóstico'), detail: String(err), fix: '' }]);
      b.disabled = false; b.textContent = L('Check now', 'Comprobar ahora');
      const ico = { ok: '✓', info: 'ℹ', warn: '⚠', error: '✕' };
      const bad = list.filter((x) => x.level === 'warn' || x.level === 'error').length;
      const summary = bad
        ? L(`${bad} ${bad === 1 ? 'item needs' : 'items need'} attention.`, `Se encontraron ${bad} ${bad === 1 ? 'aspecto que requiere' : 'aspectos que requieren'} atención.`)
        : L('✓ Everything is set up correctly.', '✓ Toda la configuración funciona correctamente.');
      return V.dialog(`<h3>${L('System check', 'Comprobación del sistema')}</h3>
        <p>${summary}</p>
        <div class="diag">${list.map((x) => `<div class="drow ${x.level}"><span class="dico">${ico[x.level] || '·'}</span><span><b>${V.esc(x.name)}</b> <span class="muted">${V.esc(x.detail)}</span>${x.fix && x.level !== 'ok' ? `<span class="dfix">${V.esc(x.fix)}</span>` : ''}</span></div>`).join('')}</div>
        <div class="btns"><button class="btn primary" value="cancel">${L('Close', 'Cerrar')}</button></div>`);
    }

    // Plan price
    if (b.dataset.plan) {
      const [id, tool] = b.dataset.plan.split('|');
      const cur = V.data.F && V.data.F.plans ? V.data.F.plans[b.dataset.plan] : null;
      const acc = V.data.S.accounts.find((a) => a.id === id);
      return V.dialog(`<h3>${L(`${V.NAMES[tool]} subscription`, `Suscripción de ${V.NAMES[tool]}`)} · ${V.esc(acc ? acc.name : '')}</h3>
        <p>${L('Enter your plan\'s monthly price to compare it with the estimated value of your usage in the last 30 days.', 'Indica el costo mensual de tu plan para compararlo con el valor estimado de tu uso en los últimos 30 días.')}</p>
        <label class="money">US$ <input type="number" name="usd" min="0" step="0.01" value="${cur || ''}" placeholder="${L('E.g. 20 or 100', 'Ej. 20 o 100')}" autofocus></label>
        <div class="btns"><button class="btn" value="cancel" formnovalidate>${L('Cancel', 'Cancelar')}</button>${cur ? `<button class="btn" value="clear" formnovalidate>${L('Remove', 'Quitar')}</button>` : ''}<button class="btn primary" value="ok">${L('Save', 'Guardar')}</button></div>`,
      async (fd, v) => {
        const usd = v === 'clear' ? null : parseFloat(String(fd.get('usd')).replace(',', '.'));
        const r = await window.api.planSet(id, tool, usd && usd > 0 ? usd : null);
        if (r.state) V.data.F = r.state;
        if (!r.ok) V.toast(`Error: ${r.error}`);
        render();
      });
    }

    // Backup
    if (b.dataset.bkPlace !== undefined) return V.views.settings.backupSet(b.dataset.bkPlace, V.data.B ? V.data.B.auto || !V.data.B.dir : true);
    if (b.id === 'bkOther') {
      const dir = await window.api.backup.pickDir();
      if (dir) await V.views.settings.backupSet(dir, V.data.B ? V.data.B.auto || !V.data.B.dir : true);
      return;
    }
    if (b.id === 'bkOff') return V.views.settings.backupSet(null, false);
    if (b.id === 'bkNow') {
      try { V.data.B = await window.api.backup.now(); V.toast(L('Backup saved', 'Copia de seguridad guardada')); } catch (err) { V.toast(`Error: ${err}`); }
      return V.views.settings.renderBackup();
    }
    if (b.dataset.bkRestore !== undefined) {
      const file = b.dataset.bkRestore || null;
      return V.dialog(`<h3>${L('Restore settings', 'Restaurar configuración')}</h3>
        <p>${L('Your current accounts and projects will be replaced by the ones in the selected backup. Your previous settings are kept as <code>folders.json.bak</code>.', 'Se reemplazarán tus cuentas y proyectos actuales por los de la copia seleccionada. Tu configuración previa se conservará como <code>folders.json.bak</code>.')}</p>
        <p>${L('Sign-ins are not part of the backup; after restoring, connect the accounts with their own sign-in again.', 'Las sesiones iniciadas no se incluyen en el respaldo; después de restaurar, conecta nuevamente las cuentas con sesión propia.')}</p>
        <div class="btns"><button class="btn" value="cancel">${L('Cancel', 'Cancelar')}</button><button class="btn primary" value="ok">${L('Restore', 'Restaurar')}</button></div>`,
      async () => {
        try {
          if (await window.api.backup.restore(file)) { V.toast(L('Settings restored', 'Configuración restaurada')); fReload(); }
        } catch (err) { V.toast(`Error: ${err}`); }
      });
    }

    // Reopen VS Code windows
    if (b.dataset.fReopen !== undefined) {
      b.disabled = true; b.textContent = L('⟳ Checking…', '⟳ Revisando…');
      try {
        const done = await window.api.folders.reopen();
        V.toast(done.length
          ? `${L('Windows synced', 'Ventanas sincronizadas')}: ${done.join(', ')}`
          : L('Every open window already has its right account.', 'Todas las ventanas abiertas ya tienen su cuenta correcta.'));
      } catch (err) { V.toast(`Error: ${String((err && err.message) || err)}`); }
      b.disabled = false; b.textContent = L('⟳ Sync windows', '⟳ Sincronizar ventanas');
      return;
    }

    // Accounts actions
    if (b.dataset.aLogin !== undefined) {
      b.disabled = true;
      const r = await window.api.profiles.open(b.dataset.aLogin);
      V.toast(r.ok ? L('Opening VS Code: sign in to Claude Code or Codex in that window.', 'Abriendo VS Code: inicia sesión en Claude Code o Codex en esa ventana.') : `Error: ${r.error}`);
      setTimeout(() => { b.disabled = false; }, 3000);
      return;
    }
    if (b.dataset.aRename !== undefined) {
      const id = b.dataset.aRename, acc = V.data.S.accounts.find((a) => a.id === id);
      return V.dialog(`<h3>${L('Rename account', 'Renombrar cuenta')}</h3>
        <label class="fl">${L('Account name', 'Nombre de la cuenta')}</label>
        <input type="text" name="name" maxlength="40" value="${V.esc(acc.name)}" placeholder="${L('E.g. Work, Personal', 'Ej. Trabajo, Personal')}" autofocus>
        <div class="btns"><button class="btn" value="cancel">${L('Cancel', 'Cancelar')}</button><button class="btn primary" value="ok">${L('Save', 'Guardar')}</button></div>`,
      (fd) => aDo(window.api.profiles.rename(id, fd.get('name')), L('Name updated', 'Nombre actualizado')));
    }
    if (b.dataset.aRemove !== undefined) {
      const id = b.dataset.aRemove, acc = V.data.S.accounts.find((a) => a.id === id);
      const n = V.data.F ? V.data.F.entries.filter((x) => x.profile === id).length : 0;
      const nm = V.esc(acc.name), normal = V.esc(V.data.S.accounts[0].name);
      const moved = !n ? '' : L(
        `${n === 1 ? 'Its project' : `Its ${n} projects`} will use "${normal}". `,
        `Los ${n} ${n === 1 ? 'proyecto asociado pasará' : 'proyectos asociados pasarán'} a usar «${normal}». `,
      );
      return V.dialog(`<h3>${L(`Remove account "${nm}"`, `Eliminar cuenta «${nm}»`)}</h3>
        <p>${moved}${L('Its local sign-in folder (<code>.claude-cuentas</code>) is kept on your computer for safety.', 'La carpeta local de sesión (<code>.claude-cuentas</code>) se conserva en tu equipo por seguridad.')}</p>
        <div class="btns"><button class="btn" value="cancel">${L('Cancel', 'Cancelar')}</button><button class="btn primary" value="ok">${L('Remove', 'Eliminar')}</button></div>`,
      () => aDo(window.api.profiles.remove(id), L('Account removed from the list', 'Cuenta eliminada de la lista')));
    }
    if (b.dataset.aAdd !== undefined) {
      const own = V.views.accounts.signInOptions(V.data.S.accounts[0].name);
      return V.dialog(`<h3>${L('New account', 'Nueva cuenta')}</h3>
        <label class="fl">${L('Account name', 'Nombre de la cuenta')}</label>
        <input type="text" name="name" maxlength="40" placeholder="${L('E.g. Work, Client, Personal', 'Ej. Trabajo, Cliente, Personal')}" required autofocus>
        <label class="fl">${L('Per tool', 'Configuración por herramienta')}</label>
        <div class="dlg-picks">${Picker.html({ name: 'claude', value: 'own', tag: 'Claude', options: own })}${Picker.html({ name: 'codex', value: 'normal', tag: 'Codex', options: own })}</div>
        <p>${L('After creating it, press <b>Connect</b> to open VS Code and sign in once.', 'Después de crearla, pulsa <b>Conectar</b> para abrir VS Code e iniciar sesión una sola vez.')}</p>
        <div class="btns"><button class="btn" value="cancel" formnovalidate>${L('Cancel', 'Cancelar')}</button><button class="btn primary" value="ok">${L('Create account', 'Crear cuenta')}</button></div>`,
      (fd) => aDo(window.api.profiles.add(fd.get('name'), fd.get('claude') === 'own', fd.get('codex') === 'own'), L('Account created: now press "Connect"', 'Cuenta creada: ahora pulsa «Conectar»')));
    }

    // Folders actions
    if (b.dataset.fOpen) {
      const path = b.dataset.fOpen, entry = V.data.F.entries.find((x) => x.path === path);
      const go = async () => {
        b.disabled = true;
        await fDo(window.api.folders.open(path), L('Opening the project in VS Code…', 'Abriendo proyecto en VS Code…'));
        setTimeout(() => { b.disabled = false; }, 3000);
      };
      const issues = await window.api.folders.check(path);
      if (!issues.length) return go();
      const pn = V.esc(entry ? entry.name : path);
      return V.dialog(`<h3>${L(`Before opening "${pn}"`, `Antes de abrir «${pn}»`)}</h3>
        ${issues.map((x) => `<p>⚠ ${V.esc(x)}</p>`).join('')}
        <p>${L('Connect the account first so Claude Code or Codex start already signed in.', 'Te sugerimos conectar la cuenta primero para que Claude Code o Codex inicien con la sesión lista.')}</p>
        <div class="btns"><button class="btn" value="cancel">${L('Cancel', 'Cancelar')}</button><button class="btn" value="ok">${L('Open anyway', 'Abrir de todos modos')}</button><button class="btn primary" value="login">${L('Connect first', 'Conectar primero')}</button></div>`,
      async (_, v) => {
        if (v === 'ok') return go();
        const r = await window.api.profiles.open(entry ? entry.profile : '');
        V.toast(r.ok ? L('Opening VS Code with that account: sign in, then open the project.', 'Abriendo VS Code con esa cuenta: inicia sesión y luego abre el proyecto.') : `Error: ${r.error}`);
      });
    }
    if (b.dataset.fFold !== undefined) return V.views.folders.toggleFold(b.dataset.fFold);
    if (b.dataset.fChange) {
      const entry = V.data.F.entries.find((x) => x.path === b.dataset.fChange);
      if (!entry) return;
      const en = V.esc(entry.name);
      return V.dialog(`<h3>${L(`Change the account of "${en}"`, `Cambiar cuenta de «${en}»`)}</h3>
        <p>${L('Each project keeps one account so histories and data from different setups never mix.', 'Cada proyecto mantiene una cuenta fija para evitar mezclar historiales o datos entre entornos distintos.')}</p>
        <div class="dlg-picks">${V.views.folders.fPicker(entry.profile, { name: 'profile' })}</div>
        <div class="btns"><button class="btn" value="cancel">${L('Cancel', 'Cancelar')}</button><button class="btn primary" value="ok">${L('Save change', 'Guardar cambio')}</button></div>`,
      (fd) => {
        const v = fd.get('profile') || '';
        if (v === entry.profile) return;
        fDo(window.api.folders.set(entry.path, v), L('Account updated for the next openings', 'Cuenta actualizada para futuras aperturas'));
      });
    }
    if (b.dataset.fDel) return fDo(window.api.folders.remove(b.dataset.fDel), L('Project removed from the list', 'Proyecto quitado de la lista'));
    if (b.dataset.fAdd) {
      const kind = b.dataset.fAdd;
      const ws = kind === 'workspace';
      return V.dialog(`<h3>${ws ? L('Add workspace', 'Agregar workspace') : L('Add project', 'Agregar proyecto')}</h3>
        <p><b>1.</b> ${L('Choose the account it opens with:', 'Selecciona la cuenta con la que se abrirá:')}</p>
        <div class="dlg-picks">${V.views.folders.fPicker('', { name: 'profile' })}</div>
        <p><b>2.</b> ${ws ? L('Then choose the .code-workspace file', 'A continuación elige el archivo .code-workspace') : L('Then choose the project folder', 'A continuación elige la carpeta del proyecto')} <span class="muted">(${L('you can pick several', 'puedes seleccionar varios')})</span>.</p>
        <div class="btns"><button class="btn" value="cancel">${L('Cancel', 'Cancelar')}</button><button class="btn primary" value="ok">${ws ? L('Choose file…', 'Elegir archivo…') : L('Choose folder…', 'Elegir carpeta…')}</button></div>`,
      (fd) => fDo(window.api.folders.pick(kind, fd.get('profile') || ''), (r) => (!r.result
        ? L('Nothing was selected', 'No se seleccionó ningún elemento')
        : r.result === 1 ? L('Project added', 'Proyecto agregado') : L(`${r.result} projects added`, `${r.result} proyectos agregados`))));
    }
  });

  // Search filter in Projects
  document.addEventListener('input', (e) => {
    if (e.target.id === 'folderSearch') {
      V.ui.folderQuery = e.target.value;
      V.views.folders.render();
    }
  });

  // Custom Picker change
  document.addEventListener('pick', (e) => {
    const p = e.target, v = e.detail.value;
    if (p.dataset.aTools !== undefined) {
      const acc = V.data.S.accounts.find((a) => a.id === p.dataset.aTools);
      const want = { claude: acc.claude.own, codex: acc.codex.own, [p.dataset.aTool]: v === 'own' };
      return aDo(window.api.profiles.tools(acc.id, want.claude, want.codex));
    }
  });

  // Switches & toggles
  document.addEventListener('change', async (e) => {
    if (e.target.id === 'autostart') { V.data.S = await window.api.setAutostart(e.target.checked); render(); }
    if (e.target.id === 'explorer') { V.data.S = await window.api.setExplorer(e.target.checked); render(); }
    if (e.target.id === 'startmenu') { V.data.S = await window.api.setStartMenu(e.target.checked); render(); }
    if (e.target.id === 'widget') { V.data.S = await window.api.setWidget(e.target.checked); render(); }
    if (e.target.id === 'notify') { V.data.S = await window.api.setNotify(e.target.checked); render(); }
    if (e.target.id === 'weekly') { V.data.S = await window.api.setWeekly(e.target.checked); render(); }
    if (e.target.id === 'tech') {
      V.ui.tech = e.target.checked;
      localStorage.setItem('tech', V.ui.tech ? '1' : '0');
      document.body.classList.toggle('tech', V.ui.tech);
      if (!V.ui.tech && V.ui.subtabs.usage === 'models') setSubtab('usage', 'overview');
      return render();
    }
    if (e.target.id === 'bkAuto') { await V.views.settings.backupSet(V.data.B && V.data.B.dir, e.target.checked); }
  });

  // Help (?) tooltips
  function helpShow(h) {
    const tip = V.$('#tip'), r = h.getBoundingClientRect();
    tip.innerHTML = `<div class="hl">${V.esc(h.dataset.help)}</div>`;
    tip.hidden = false;
    tip.style.left = `${Math.max(8, Math.min(innerWidth - tip.offsetWidth - 8, r.left - 10))}px`;
    tip.style.top = `${r.bottom + tip.offsetHeight + 12 > innerHeight ? r.top - tip.offsetHeight - 6 : r.bottom + 6}px`;
  }
  const helpHide = () => { V.$('#tip').hidden = true; };
  document.addEventListener('mouseover', (e) => { const h = e.target.closest('.help'); if (h) helpShow(h); });
  document.addEventListener('mouseout', (e) => { if (e.target.closest('.help')) helpHide(); });
  document.addEventListener('focusin', (e) => { if (e.target.classList && e.target.classList.contains('help')) helpShow(e.target); });
  document.addEventListener('focusout', (e) => { if (e.target.classList && e.target.classList.contains('help')) helpHide(); });

  // Window & backend wiring
  window.addEventListener('resize', () => { clearTimeout(window.__rz); window.__rz = setTimeout(render, 120); });
  window.addEventListener('focus', () => { if (V.ui.view === 'folders') { fReload(); loadFolderExtras(); } });
  window.matchMedia('(prefers-color-scheme: light)').addEventListener('change', render);
  setInterval(render, 60e3);

  // Language: the backend keeps the choice; a change repaints the static texts (i18n.js)
  // and everything rendered from scripts.
  async function setLanguage(lang) {
    if (window.I18n.set(lang)) showView(V.ui.view);
    V.data.S = await window.api.setLanguage(lang);
    render();
  }
  function onState(s) {
    V.data.S = s;
    window.Pricing.setTable(s.prices);
    if (s.lang && window.I18n.set(s.lang)) return showView(V.ui.view);
    render();
  }

  window.api.onState(onState);
  window.api.onGoto((v) => showView(v));
  if (location.hash.length > 1) V.ui.view = location.hash.slice(1);
  window.api.getState().then((s) => { onState(s); showView(V.ui.view); });

  document.addEventListener('contextmenu', (e) => {
    if (!e.target.closest('input, textarea, [contenteditable="true"]')) e.preventDefault();
  });
})();
