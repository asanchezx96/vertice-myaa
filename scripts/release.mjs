// Checks that a version is ready to publish: the same number everywhere and its notes written
// (docs/releases/<version>.md). `node scripts/release.mjs [v2.3.0]`: with a tag, it must be that one.
import { readFileSync } from 'node:fs';

const read = (file) => readFileSync(new URL(`../${file}`, import.meta.url), 'utf8');
const { version } = JSON.parse(read('package.json'));
const lock = JSON.parse(read('package-lock.json'));
const found = {
  'package-lock.json': lock.version,
  'package-lock.json (packages)': lock.packages[''].version,
  'src-tauri/tauri.conf.json': JSON.parse(read('src-tauri/tauri.conf.json')).version,
  'src-tauri/Cargo.toml': /^version = "(.+)"$/m.exec(read('src-tauri/Cargo.toml'))?.[1],
  'src-tauri/Cargo.lock': /name = "vertice"\r?\nversion = "(.+)"/.exec(read('src-tauri/Cargo.lock'))?.[1],
};
const tag = process.argv[2];
if (tag) found['the tag'] = tag.replace(/^v/, '');

const wrong = Object.entries(found)
  .filter(([, v]) => v !== version)
  .map(([where, v]) => `${where} says ${v}, package.json ${version}`);
const notes = `docs/releases/${version}.md`;
try {
  if (!read(notes).trim()) wrong.push(`${notes} is empty`);
} catch {
  wrong.push(`${notes} is missing`);
}
if (wrong.length) {
  console.error(wrong.join('\n'));
  process.exit(1);
}
console.log(notes);
