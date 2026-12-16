// Quick project search (Ctrl+Alt+P).
import '../../launcher.css';

import { commands, foldersCheck, type EntryView, type View } from '../lib/api';
import { categoryIn, isFav, loadCats, loadFavs, loadProjCats } from '../lib/categories';
import { esc } from '../lib/format';
import { match } from '../lib/fuzzy';
import { apply as applyTexts, locale, setLang, t } from '../lib/i18n';

let F: View = { profiles: [], entries: [], plans: {} };
let shown: { e: EntryView; score: number; hits: number[] }[] = [];
let sel = 0;
/** The project whose sign-in warning was shown: Enter again opens it anyway. */
let confirmed: string | null = null;

// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element type
const $ = <T extends HTMLElement = HTMLElement>(s: string) => document.querySelector(s) as T;
const uses: Record<string, number> = (() => {
  try {
    return JSON.parse(localStorage.getItem('launcherUses') ?? '{}') as Record<string, number>;
  } catch {
    return {};
  }
})();

function mark(text: string, hits: number[]): string {
  const set = new Set(hits);
  // By UTF-16 unit, like the indexes match() gives.
  return text
    .split('')
    .map((c, i) => (set.has(i) ? `<mark>${esc(c)}</mark>` : esc(c)))
    .join('');
}

function render(): void {
  const q = $<HTMLInputElement>('#q').value.trim().toLowerCase().replace(/\s+/g, '');
  const cats = loadCats();
  const projCats = loadProjCats();
  const favs = loadFavs();
  shown = F.entries
    .flatMap((e) => {
      const cat = categoryIn(cats, projCats, e.path);
      const favBoost = isFav(favs, e.path) ? 1000 : 0;
      if (!q) return [{ e, score: favBoost + (uses[e.path] ?? 0), hits: [] }];
      const byName = match(q, e.name);
      const byCat = cat ? match(q, cat) : null;
      const m = byName ?? byCat ?? (q.length > 2 ? match(q, e.path) : null);
      return m ? [{ e, score: m.score + (favBoost ? 4 : 0) + (uses[e.path] ?? 0) * 0.2, hits: byName ? m.hits : [] }] : [];
    })
    .sort((a, b) => b.score - a.score || a.e.name.localeCompare(b.e.name, locale()));

  sel = Math.min(sel, Math.max(0, shown.length - 1));
  const l = t.launcher;
  $('#list').innerHTML = shown.length
    ? shown
        .map(({ e, hits }, i) => {
          const p = F.profiles.find((x) => x.id === e.profile);
          const ok = e.exists && !e.missing;
          const cat = categoryIn(cats, projCats, e.path);
          const fav = isFav(favs, e.path);
          return `<li role="option" data-i="${i}" class="${i === sel ? 'on' : ''}${ok ? '' : ' off'}" aria-selected="${i === sel}">
      <span class="title-row">${fav ? '<span class="star">★</span>' : ''}<b>${e.kind === 'workspace' ? '🗂 ' : ''}${mark(e.name, hits)}</b>${cat ? `<span class="lcat">${esc(cat)}</span>` : ''}</span>
      <span class="acct"><i style="background:${p ? (p.color ?? '#777') : 'var(--critical)'}"></i>${esc(p ? p.name : t.common.removedAccount)}${ok && p ? `<button type="button" class="term" data-term="${i}" title="${esc(t.common.terminalTitle)}" aria-label="${esc(t.common.terminal)}" tabindex="-1">&gt;_</button>` : ''}</span>
      <span class="path">${esc(e.path)}${ok ? '' : l.notAvailable}</span>
    </li>`;
        })
        .join('')
    : `<li class="empty">${F.entries.length ? l.noMatch : l.noProjects}</li>`;

  document.querySelector('#list li.on')?.scrollIntoView({ block: 'nearest' });
}

async function open(i: number): Promise<void> {
  const it = shown[i];
  if (!it?.e.exists || it.e.missing) return;
  if (confirmed !== it.e.path) {
    const issues = await foldersCheck(it.e.path);
    if (issues.length) {
      confirmed = it.e.path;
      const warn = $('#warn');
      warn.innerHTML = issues.map((x) => `<p>⚠ ${esc(x)}</p>`).join('') + `<p>${t.launcher.again}</p>`;
      warn.hidden = false;
      return;
    }
  }
  uses[it.e.path] = (uses[it.e.path] ?? 0) + 1;
  localStorage.setItem('launcherUses', JSON.stringify(uses));
  await commands.foldersOpen(it.e.path).catch(() => null);
  void commands.launcherClose();
}

/** A terminal in the project with its account (Ctrl+Enter or the >_ button). */
async function terminal(i: number): Promise<void> {
  const it = shown[i];
  if (!it?.e.exists || it.e.missing) return;
  const ok = await commands
    .foldersTerminal(it.e.path)
    .then(() => true)
    .catch(() => false);
  if (ok) void commands.launcherClose();
}

const clearWarn = () => {
  confirmed = null;
  $('#warn').hidden = true;
};
$('#q').addEventListener('input', () => {
  sel = 0;
  clearWarn();
  render();
});
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') return void commands.launcherClose();
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    sel = e.key === 'ArrowDown' ? Math.min(shown.length - 1, sel + 1) : Math.max(0, sel - 1);
    clearWarn();
    render();
    e.preventDefault();
  }
  if (e.key === 'Enter') void (e.ctrlKey ? terminal(sel) : open(sel));
});
$('#list').addEventListener('click', (e) => {
  const term = (e.target as Element).closest<HTMLElement>('[data-term]');
  if (term) return void terminal(Number(term.dataset.term));
  const li = (e.target as Element).closest<HTMLElement>('li[data-i]');
  if (li) void open(Number(li.dataset.i));
});
document.addEventListener('contextmenu', (e) => {
  if (!(e.target as Element).closest('input')) e.preventDefault();
});

function applyTheme(): void {
  const th = localStorage.getItem('theme') ?? 'auto';
  if (th === 'dark' || th === 'light') document.documentElement.setAttribute('data-theme', th);
  else document.documentElement.removeAttribute('data-theme');
}

applyTheme();
applyTexts();
void commands
  .stateGet()
  .then((s) => {
    if (setLang(s.lang)) render();
  })
  .catch(() => undefined);
void commands
  .foldersGet()
  .then((v) => (F = v))
  .catch(() => undefined)
  .finally(() => {
    render();
    $('#q').focus();
  });
