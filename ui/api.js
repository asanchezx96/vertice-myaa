'use strict';
// Adapter between the pages and the Rust backend (Tauri commands + the "state" event).
(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  const msg = (e) => String((e && e.message) || e);
  // Commands that fail reject with a message; this turns that into { ok: false, error }.
  const folderCall = (p) => p.then(
    (r) => ({ ok: true, result: r.result, state: r.state }),
    async (e) => ({ ok: false, error: msg(e), state: await invoke('folders_get').catch(() => null) }),
  );

  window.api = {
    getState: () => invoke('state_get'),
    refresh: () => invoke('refresh'),
    setAutostart: (on) => invoke('set_autostart', { on }),
    setWidget: (on) => invoke('set_widget', { on }),
    setNotify: (on) => invoke('set_notify', { on }),
    setWeekly: (on) => invoke('set_weekly', { on }),
    launcherClose: () => invoke('launcher_close'),
    log: () => invoke('log_get'),
    openDataDir: () => invoke('data_dir_open'),
    diagnose: () => invoke('diagnose'),
    setLanguage: (lang) => invoke('set_language', { lang }),
    planSet: (id, tool, usd) => folderCall(invoke('plan_set', { id, tool, usd })),
    onGoto: (cb) => listen('goto', (e) => cb(e.payload)),
    backup: {
      get: () => invoke('backup_get'),
      set: (dir, auto) => invoke('backup_set', { dir, auto }),
      pickDir: () => invoke('backup_pick_dir'),
      now: () => invoke('backup_now'),
      restore: (file) => invoke('backup_restore', { file }),
    },
    setExplorer: (on) => invoke('set_explorer', { on }).catch(() => invoke('state_get')),
    setStartMenu: (on) => invoke('set_start_menu', { on }).catch(() => invoke('state_get')),
    onState: (cb) => listen('state', (e) => cb(e.payload)),
    widgetHeight: (h) => invoke('widget_height', { h }),
    widgetMenu: () => invoke('widget_menu'),
    openPanel: () => invoke('open_panel'),
    startDrag: () => window.__TAURI__.window.getCurrentWindow().startDragging(),
    folders: {
      get: () => invoke('folders_get').then((state) => ({ ok: true, state }), (e) => ({ ok: false, error: msg(e), state: null })),
      pick: (kind, profile) => folderCall(invoke('folders_pick', { kind, profile })),
      set: (path, profile) => folderCall(invoke('folders_set', { path, profile })),
      remove: (path) => folderCall(invoke('folders_remove', { path })),
      open: (path) => folderCall(invoke('folders_open', { path })),
      reopen: () => invoke('folders_reopen'),
      suggest: () => invoke('folders_suggest'),
      add: (paths, profile) => folderCall(invoke('folders_add', { paths, profile })),
      git: () => invoke('folders_git'),
      check: (path) => invoke('folders_check', { path }).catch(() => []),
      memory: () => invoke('folders_memory'),
    },
    // Accounts (sign-in places); same { ok, result, state } answer as the folders.
    profiles: {
      add: (name, claude, codex) => folderCall(invoke('profile_add', { name, claude, codex })),
      rename: (id, name) => folderCall(invoke('profile_rename', { id, name })),
      tools: (id, claude, codex) => folderCall(invoke('profile_tools', { id, claude, codex })),
      remove: (id) => folderCall(invoke('profile_remove', { id })),
      open: (id) => folderCall(invoke('profile_open', { id })),
    },
  };
})();
