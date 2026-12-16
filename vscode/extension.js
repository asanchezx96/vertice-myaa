'use strict';
// Vértice inside VS Code.
// A window opened from VS Code (File › Open Recent, dragging a folder…) inherits the
// environment of the window it was opened from, so Claude Code and Codex would use that other
// window's account. This extension starts before them ("*"), looks up which account the project
// has in Vértice (folders.json) and, if the window carries another one, fixes it in place:
//  - CLAUDE_CONFIG_DIR / CODEX_HOME of the extension host process, which Claude Code and Codex
//    read every time they start their session (and the processes they launch inherit);
//  - the same variables in this window's new terminals.
// If Claude Code or Codex were already running (e.g. a restored panel), that is not enough:
// then Vértice reopens the window with its account, without asking (vertice.exe --reopen).
// It only reads Vértice's folders.json and settings.json; it never touches sign-ins nor calls
// any server. Messages follow Vértice's language, or VS Code's when Vértice has none saved.
const vscode = require('vscode');
const fs = require('fs');
const path = require('path');
const cp = require('child_process');

const DIR = path.join(process.env.APPDATA || '', 'com.faro.ai-tokens');
const DATA = path.join(DIR, 'folders.json');
const BASE = path.join(process.env.USERPROFILE || '', '.claude-cuentas');
const EXE = path.join(process.env.LOCALAPPDATA || '', 'Programs', 'Vertice', 'vertice.exe');
const TOOLS = ['anthropic.claude-code', 'openai.chatgpt'];

const low = (p) => path.resolve(p).toLowerCase().replace(/\\+$/, '');
const within = (p, base) => { const a = low(p), b = low(base); return a === b || a.startsWith(`${b}\\`); };
const envDir = (k) => (process.env[k] ? low(process.env[k]) : null);

function readJson(file) {
  try { return JSON.parse(fs.readFileSync(file, 'utf8')); } catch { return null; }
}
const readConfig = () => readJson(DATA);

function spanish() {
  const s = readJson(path.join(DIR, 'settings.json'));
  return s && s.lang ? s.lang === 'es' : vscode.env.language.startsWith('es');
}
const L = (en, es) => (spanish() ? es : en);
// Workspace file, or the first folder of the window.
function target() {
  const wf = vscode.workspace.workspaceFile;
  if (wf && wf.scheme === 'file') return wf.fsPath;
  const f = vscode.workspace.workspaceFolders;
  return f && f.length && f[0].uri.scheme === 'file' ? f[0].uri.fsPath : null;
}
const normalName = (cfg) => cfg.normal_name || 'Normal';
// The account this window has now, from its environment.
function windowAccount(cfg) {
  const c = envDir('CLAUDE_CONFIG_DIR'), x = envDir('CODEX_HOME');
  if (!c && !x) return normalName(cfg);
  const p = (cfg.profiles || []).find((p) => (c && low(path.join(BASE, p.id, 'claude')) === c) || (x && low(path.join(BASE, p.id, 'codex')) === x));
  return p ? p.name : L('another account', 'otra cuenta');
}
function workspaceFolders(wsFile) {
  try {
    const raw = fs.readFileSync(wsFile, 'utf8')
      .replace(/\/\*[\s\S]*?\*\//g, '')
      .replace(/^\s*\/\/.*$/gm, '')
      .replace(/,\s*([}\]])/g, '$1');
    const data = JSON.parse(raw);
    const base = path.dirname(wsFile);
    return (data.folders || [])
      .map((f) => (f && typeof f.path === 'string' ? path.resolve(base, f.path) : null))
      .filter(Boolean);
  } catch {
    return [];
  }
}
// The account the project should have: its name and the folders each tool must use
// (null = the normal place, i.e. no variable).
function projectAccount(cfg, t) {
  let owner = null, bestLen = -1, bestDirect = false;
  for (const e of cfg.entries || []) {
    if (within(t, e.path)) {
      const len = e.path.length;
      if (len > bestLen || (len === bestLen && !bestDirect)) { owner = e; bestLen = len; bestDirect = true; }
    } else if (/\.code-workspace$/i.test(e.path)) {
      for (const wf of workspaceFolders(e.path)) {
        if (within(t, wf) && wf.length > bestLen) { owner = e; bestLen = wf.length; bestDirect = false; }
      }
    }
  }
  if (!owner) return null; // not a Vértice project
  const p = owner.profile ? (cfg.profiles || []).find((x) => x.id === owner.profile) : null;
  if (owner.profile && !p) return null; // its account was removed: Vértice says so in Projects
  return {
    name: p ? p.name : normalName(cfg),
    claude: p && p.claude ? path.join(BASE, p.id, 'claude') : null,
    codex: p && p.codex ? path.join(BASE, p.id, 'codex') : null,
  };
}
const matches = (want) => (want.claude ? low(want.claude) : null) === envDir('CLAUDE_CONFIG_DIR') && (want.codex ? low(want.codex) : null) === envDir('CODEX_HOME');

function reopen(t) {
  if (!fs.existsSync(EXE)) {
    vscode.window.showErrorMessage(L(
      'Vértice is not installed: open this project from Vértice (Projects › Open).',
      'No encontré Vértice instalado: abre este proyecto desde Vértice (Proyectos › Abrir).',
    ));
    return false;
  }
  // Vértice (already running, or started in the tray) closes this window and opens it with its account.
  cp.spawn(EXE, ['--reopen', t], { detached: true, stdio: 'ignore' }).unref();
  return true;
}

// Sets the variables of this window to `want`.
function applyEnv(ctx, want) {
  const terms = ctx.environmentVariableCollection;
  terms.persistent = false;
  terms.description = `${L('Vértice account', 'Cuenta de Vértice')}: ${want.name}`;
  for (const [k, v] of [['CLAUDE_CONFIG_DIR', want.claude], ['CODEX_HOME', want.codex]]) {
    if (v) {
      process.env[k] = v;
      terms.replace(k, v);
    } else {
      delete process.env[k];
      // A terminal cannot have a variable removed. Claude Code treats an empty one as unset;
      // Codex does not, so it gets its normal folder (the same as unset).
      terms.replace(k, k === 'CODEX_HOME' ? path.join(process.env.USERPROFILE || '', '.codex') : '');
    }
  }
}

function activate(ctx) {
  const cfg = readConfig();
  if (!cfg) return;
  const t = target();
  const want = t ? projectAccount(cfg, t) : null;

  const bar = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 0);
  bar.tooltip = L('Vértice account Claude Code and Codex use in this window', 'Cuenta de Vértice con la que Claude Code y Codex trabajan en esta ventana');
  ctx.subscriptions.push(bar);
  ctx.subscriptions.push(vscode.commands.registerCommand('vertice.reopen', () => {
    if (t) reopen(t); else vscode.window.showInformationMessage(L('This window has no project open.', 'Esta ventana no tiene un proyecto abierto.'));
  }));

  if (want && !matches(want)) {
    const before = windowAccount(cfg);
    const running = TOOLS.filter((id) => { const e = vscode.extensions.getExtension(id); return e && e.isActive; });
    if (running.length && reopen(t)) {
      // Already started with the other account: only reopening fixes it.
      bar.text = `$(sync~spin) ${L('Reopening with', 'Reabriendo con')} ${want.name}…`;
      bar.show();
      return;
    }
    applyEnv(ctx, want);
    vscode.window.setStatusBarMessage(L(
      `Vértice: this project uses the account ${want.name} (the window came with ${before})`,
      `Vértice: este proyecto usa la cuenta ${want.name} (la ventana venía con ${before})`,
    ), 8000);
  }
  bar.text = `$(account) ${want ? want.name : windowAccount(cfg)}`;
  bar.show();
}

function deactivate() {}
module.exports = { activate, deactivate };
