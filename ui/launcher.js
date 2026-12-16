'use strict';
// Quick project search (Ctrl+Alt+P).
let F = { profiles: [], entries: [] }, shown = [], sel = 0;
let confirmed = null;
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const uses = JSON.parse(localStorage.getItem('launcherUses') || '{}');

function match(q, text) {
  const t = text.toLowerCase(); let score = 0, from = 0, last = -2; const hits = [];
  for (const ch of q) {
    const i = t.indexOf(ch, from);
    if (i < 0) return null;
    score += (i === last + 1 ? 3 : 0) + (i === 0 || /[\s\\/_.-]/.test(t[i - 1]) ? 2 : 0) - Math.min(i - from, 5) * 0.1;
    hits.push(i); last = i; from = i + 1;
  }
  return { score, hits };
}

function mark(text, hits) {
  const set = new Set(hits);
  return [...text].map((c, i) => (set.has(i) ? `<mark>${esc(c)}</mark>` : esc(c))).join('');
}

function render() {
  const q = $('#q').value.trim().toLowerCase().replace(/\s+/g, '');
  shown = F.entries.map((e) => {
    if (!q) return { e, score: uses[e.path] || 0, hits: [] };
    const m = match(q, e.name) || (q.length > 2 && match(q, e.path));
    return m && { e, score: m.score + (uses[e.path] || 0) * 0.2, hits: match(q, e.name) ? m.hits : [] };
  }).filter(Boolean).sort((a, b) => b.score - a.score || a.e.name.localeCompare(b.e.name, window.I18n.locale()));

  sel = Math.min(sel, Math.max(0, shown.length - 1));
  $('#list').innerHTML = shown.length ? shown.map(({ e, hits }, i) => {
    const p = F.profiles.find((x) => x.id === e.profile);
    const ok = e.exists && !e.missing;
    return `<li role="option" data-i="${i}" class="${i === sel ? 'on' : ''}${ok ? '' : ' off'}" aria-selected="${i === sel}">
      <b>${e.kind === 'workspace' ? '🗂 ' : ''}${mark(e.name, hits)}</b>
      <span class="acct"><i style="background:${p ? (p.color || '#777') : 'var(--critical)'}"></i>${esc(p ? p.name : L('Removed account', 'Cuenta eliminada'))}</span>
      <span class="path">${esc(e.path)}${ok ? '' : L(' — not available', ' — no disponible')}</span>
    </li>`;
  }).join('') : `<li class="empty">${F.entries.length
    ? L('No project with that name.', 'No se encontraron proyectos con ese nombre.')
    : L('No linked projects yet. Add them in the Projects section of Vértice.', 'Aún no tienes proyectos vinculados. Agrégalos desde la sección Proyectos en Vértice.')}</li>`;

  const on = $('#list li.on');
  if (on) on.scrollIntoView({ block: 'nearest' });
}

async function open(i) {
  const it = shown[i];
  if (!it || !it.e.exists || it.e.missing) return;
  if (confirmed !== it.e.path) {
    const issues = await window.api.folders.check(it.e.path);
    if (issues.length) {
      confirmed = it.e.path;
      $('#warn').innerHTML = issues.map((x) => `<p>⚠ ${esc(x)}</p>`).join('') + `<p>${L('Press <b>Enter</b> again to open it anyway, or <b>Esc</b> to cancel.', 'Pulsa <b>Enter</b> nuevamente para abrir de todos modos, o <b>Esc</b> para cancelar.')}</p>`;
      $('#warn').hidden = false;
      return;
    }
  }
  uses[it.e.path] = (uses[it.e.path] || 0) + 1;
  localStorage.setItem('launcherUses', JSON.stringify(uses));
  await window.api.folders.open(it.e.path);
  window.api.launcherClose();
}

const clearWarn = () => { confirmed = null; $('#warn').hidden = true; };
$('#q').addEventListener('input', () => { sel = 0; clearWarn(); render(); });
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') return window.api.launcherClose();
  if (e.key === 'ArrowDown') { sel = Math.min(shown.length - 1, sel + 1); clearWarn(); render(); e.preventDefault(); }
  if (e.key === 'ArrowUp') { sel = Math.max(0, sel - 1); clearWarn(); render(); e.preventDefault(); }
  if (e.key === 'Enter') open(sel);
});
$('#list').addEventListener('click', (e) => { const li = e.target.closest('li[data-i]'); if (li) open(+li.dataset.i); });
document.addEventListener('contextmenu', (e) => { if (!e.target.closest('input')) e.preventDefault(); });
window.api.getState().then((s) => { if (s.lang && window.I18n.set(s.lang)) render(); }).catch(() => {});
window.api.folders.get().then((r) => { if (r.state) F = r.state; render(); $('#q').focus(); });
