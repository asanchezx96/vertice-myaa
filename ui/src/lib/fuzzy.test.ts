import { expect, it } from 'vitest';
import { match } from './fuzzy';

it('finds the letters in order and prefers word starts and runs', () => {
  expect(match('vrt', 'Vertice')?.hits).toEqual([0, 2, 3]);
  expect(match('xyz', 'Vertice')).toBeNull();
  const start = match('ap', 'my-app')?.score ?? 0;
  const middle = match('ap', 'snapshot')?.score ?? 0;
  expect(start).toBeGreaterThan(middle);
});
