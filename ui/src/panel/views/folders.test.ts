import { expect, it } from 'vitest';
import type { EntryView } from '../../lib/api';
import { folderTree } from './folders';

const entry = (path: string): EntryView => ({
  path,
  name: path.split('\\').pop() ?? path,
  kind: 'folder',
  exists: true,
  profile: '',
  missing: false,
  workspaceFolders: [],
});

it('groups the folders by path and joins single-child chains', () => {
  const tree = folderTree([entry('C:\\work\\clients\\a'), entry('C:\\work\\clients\\b'), entry('D:\\x')], 'en-US');
  expect(tree.map((n) => [n.name, n.count])).toEqual([
    ['C:\\work\\clients', 2],
    ['D:', 1],
  ]);
  expect(tree[0]?.kids.map((k) => k.entry?.path)).toEqual(['C:\\work\\clients\\a', 'C:\\work\\clients\\b']);
});

it('puts groups before folders', () => {
  const [root] = folderTree([entry('C:\\w\\z'), entry('C:\\w\\a\\one'), entry('C:\\w\\a\\two')], 'en-US');
  expect(root?.kids.map((k) => k.name)).toEqual(['a', 'z']);
});
