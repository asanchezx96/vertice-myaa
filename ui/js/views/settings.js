'use strict';
// ==========================================================================
// Vértice — Settings view (and cloud backup)
// ==========================================================================

window.Vertice.views.settings = (() => {
  const V = window.Vertice;

  function renderBackup() {
    const el = V.$('#backup'), B = V.data.B;
    if (!el || !B) return;
    const same = (a, b) => a && b && a.toLowerCase() === b.toLowerCase();
    const known = B.places.some((p) => same(p.path, B.dir));
    const places = B.places.map((p) => `<button class="place${same(p.path, B.dir) ? ' on' : ''}" data-bk-place="${V.esc(p.path)}" title="${V.esc(p.path)}"><b>${V.esc(p.name)}</b><span>${V.esc(p.path)}</span></button>`).join('')
      + (B.dir && !known ? `<button class="place on" data-bk-place="${V.esc(B.dir)}"><b>${L('Selected folder', 'Carpeta seleccionada')}</b><span>${V.esc(B.dir)}</span></button>` : '')
      + `<button class="place" id="bkOther"><b>${L('Choose another folder…', 'Elegir otra carpeta…')}</b><span>${L('Any synced folder on your computer', 'Cualquier carpeta sincronizada en tu equipo')}</span></button>`;

    const saved = (B.saved || []).map((x) => `<div class="bkrow">
      <span><b>${V.esc(x.machine)}</b> · ${new Date(x.created).toLocaleString(V.locale())}</span>
      <button class="btn small" data-bk-restore="${V.esc(x.path)}">${L('Restore', 'Restaurar')}</button>
    </div>`).join('');

    const fromFile = `<button class="btn small" data-bk-restore="">${L('Restore from file…', 'Restaurar desde archivo…')}</button>`;
    el.innerHTML = `<h2 class="sh">${L('Cloud backup', 'Respaldo en la nube')}</h2>
      <p class="note" style="margin-bottom:4px">${L(
        'Save your accounts and projects setup to OneDrive, Google Drive, Dropbox or iCloud to restore it easily on another computer. It does not include passwords or sign-ins.',
        'Guarda tu configuración de cuentas y proyectos en OneDrive, Google Drive, Dropbox o iCloud para recuperarla fácilmente en otro equipo. No incluye contraseñas ni sesiones.',
      )}</p>
      <div class="bkq">${B.dir ? L('✓ Active backup location:', '✓ Ubicación activa para copias de seguridad:') : L('Choose a synced location:', 'Selecciona una ubicación de sincronización:')}</div>
      <div class="places">${places}</div>
      ${B.places.length ? '' : `<p class="note">${L(
        'OneDrive, Google Drive, Dropbox or iCloud were not found on this computer. You can choose any folder by hand.',
        'No se detectó OneDrive, Google Drive, Dropbox ni iCloud instalados en este equipo. Puedes elegir cualquier carpeta manualmente.',
      )}</p>`}
      ${B.dir ? `<label class="row">
          <span><b>${L('Automatic backup', 'Copia automática')}</b><span class="muted">${L('Updates the backup every time you change your accounts or projects.', 'Actualiza el respaldo cada vez que modifiques tus cuentas o proyectos.')}</span></span>
          <input type="checkbox" class="sw" id="bkAuto"${B.auto ? ' checked' : ''}>
        </label>
        <div class="bkbtns">
          <button class="btn small primary" id="bkNow">${L('Back up now', 'Guardar copia ahora')}</button>
          ${fromFile}
          <button class="btn small ghost" id="bkOff">${L('Turn off location', 'Desactivar ubicación')}</button>
          <span class="note" style="margin-left:auto">${B.last ? `${L('Last backup', 'Último respaldo')}: ${new Date(B.last).toLocaleString(V.locale())}` : L('No backups saved yet', 'Sin copias guardadas aún')}</span>
        </div>
        ${saved ? `<div class="bklist"><div class="note"><b>${L('Backups in this folder', 'Copias disponibles en esta carpeta')}</b></div>${saved}</div>` : ''}`
        : `<div class="bkbtns">${fromFile}</div>`}`;
  }

  async function loadBackup() {
    try { V.data.B = await window.api.backup.get(); } catch { V.data.B = null; }
    renderBackup();
  }

  async function backupSet(dir, auto) {
    try { V.data.B = await window.api.backup.set(dir || null, !!auto); } catch (err) { V.toast(`Error: ${err}`); }
    renderBackup();
  }

  function render() {
    const S = V.data.S;
    if (!S) return;
    V.$('#autostart').checked = !!S.autostart;
    V.$('#explorer').checked = !!S.explorer;
    V.$('#startmenu').checked = !!S.startMenu;
    V.$('#widget').checked = !!S.widget;
    V.$('#notify').checked = !!S.notify;
    V.$('#weekly').checked = !!S.weekly;
    V.$('#tech').checked = V.ui.tech;
    V.$('#lhotkey').textContent = (S.launcherHotkey || '').replace('Control', 'Ctrl');
    V.$('#hotkey').textContent = (S.hotkey || '').replace('Control', 'Ctrl');
    V.$$('#themeSeg button').forEach((b) => b.classList.toggle('on', b.dataset.v === V.ui.theme));
    V.$$('#langSeg button').forEach((b) => b.classList.toggle('on', b.dataset.v === window.I18n.lang));
    renderBackup();
  }

  return { render, loadBackup, backupSet, renderBackup };
})();
