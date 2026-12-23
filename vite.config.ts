import { resolve } from 'node:path';
import { defineConfig } from 'vitest/config';

// The pages live in ui/ (one entry per window); the build goes to dist/, which Tauri embeds.
// `tauri dev` serves them from the dev server instead (see src-tauri/tauri.conf.json).
const ui = resolve(import.meta.dirname, 'ui');

export default defineConfig({
  root: ui,
  // Tauri expects a fixed port and fails if it is taken, rather than trying another.
  server: { port: 1420, strictPort: true },
  clearScreen: false,
  build: {
    outDir: resolve(import.meta.dirname, 'dist'),
    emptyOutDir: true,
    // WebView2 (Chromium) is the only target.
    target: 'chrome120',
    rolldownOptions: {
      input: {
        panel: resolve(ui, 'index.html'),
        widget: resolve(ui, 'widget.html'),
        launcher: resolve(ui, 'launcher.html'),
        chat: resolve(ui, 'chat.html'),
        quick: resolve(ui, 'quick.html'),
      },
    },
  },
  test: {
    root: import.meta.dirname,
    environment: 'jsdom',
    include: ['ui/src/**/*.test.ts'],
  },
});
