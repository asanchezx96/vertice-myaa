// Runs Vitest from "C:\..." even when the shell started in "c:\..." (Git Bash does that):
// with a lower-case drive letter Vitest loads itself twice on Windows and finds no tests.
import { spawnSync } from 'node:child_process';
import { resolve } from 'node:path';

const upper = (p) => p.replace(/^[a-z]:/, (d) => d.toUpperCase());
const bin = upper(resolve(import.meta.dirname, '../node_modules/vitest/vitest.mjs'));
const r = spawnSync(process.execPath, [bin, ...process.argv.slice(2)], { cwd: upper(process.cwd()), stdio: 'inherit' });
process.exit(r.status ?? 1);
