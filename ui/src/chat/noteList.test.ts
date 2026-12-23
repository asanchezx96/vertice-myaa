import { describe, expect, it } from 'vitest';

import { changed, foundHtml, listHtml, readable } from './noteList';

const note = (path: string, at = 0, log = false) => ({ path, at, log });
const none = new Set<string>();
const rows = (html: string) => {
  document.body.innerHTML = html;
  return [...document.querySelectorAll('li')].map((l) =>
    l.className === 'sec' ? `# ${l.textContent}` : [...l.querySelectorAll('b, small, i')].map((x) => x.textContent).join(' | '),
  );
};

describe('the list of the notes', () => {
  const all = [
    note('Log/23-12-2026.md', 9, true),
    note('Work/10 Later/plan_of_the_shop.md', 8),
    note('Work/2 Tests/Till.md', 7),
    note('Work/Meetings/07-12-2026/texts/one.md', 6),
    note('Work/Meetings/20-11-2026/README.md', 5),
    note('Rules.md', 4),
    note('Work/00 Tasks.md', 3),
  ];

  it('has the last ones changed, without the logs, and the folders closed', () => {
    expect(rows(listHtml(all, none))).toEqual([
      '# Recent',
      'Plan of the shop | Work › 10 Later',
      'Till | Work › 2 Tests',
      'one | Work › Meetings › 07-12-2026 › texts',
      '20-11-2026 · README | Work › Meetings › 20-11-2026',
      'Rules | ',
      '# Folders',
      'Log | 1',
      'Work | 5',
      'Rules',
    ]);
  });

  it('opens the folders in the order anyone expects', () => {
    expect(rows(listHtml(all, new Set(['Work', 'Work/Meetings']))).slice(8)).toEqual([
      'Work | 5',
      '2 Tests | 1',
      '10 Later | 1',
      'Meetings | 2',
      // The last day first, and what only has a folder in one line.
      '07-12-2026 › texts | 1',
      '20-11-2026 | 1',
      '00 Tasks',
      'Rules',
    ]);
    expect(document.querySelector('[data-dir="Work/Meetings/07-12-2026"]')?.getAttribute('aria-expanded')).toBe('false');
    expect(rows(listHtml(all, new Set(['Work', 'Work/Meetings', 'Work/Meetings/07-12-2026'])))).toContain('one');
    expect(rows(listHtml([note('A/b.md')], none))).toEqual(['# Folders', 'A | 1']);
    expect(rows(listHtml([], none))).toHaveLength(1);
  });

  it('finds what has every word, with or without accents, by the name before the folder', () => {
    const some = [note('Café/Menu.md', 3), note('Home/Café.md', 1), note('Home/<b>x.md', 2)];
    expect(rows(foundHtml(some, ' cafe'))).toEqual(['# 2 notes', 'Café | Home', 'Menu | Café']);
    expect([...document.querySelectorAll('mark')].map((m) => m.textContent)).toEqual(['Café', 'Café']);
    expect(rows(foundHtml(some, 'menu CAFE'))).toEqual(['# 1 note', 'Menu | Café']);
    expect(rows(foundHtml(some, 'b>'))).toEqual(['# 1 note', '<b>x | Home']);
    expect(rows(foundHtml(all, 'tll'))).toEqual(['# 1 note', 'Till | Work › 2 Tests']);
    expect(rows(foundHtml(all, 'zz'))).toEqual(['']);
  });

  it('reads the names and says when they were changed', () => {
    expect([readable('control_de_accesos'), readable('iPad'), readable('_')]).toEqual(['Control de accesos', 'iPad', '_']);
    const now = new Date(2026, 11, 23, 12);
    const at = (...d: [number, number, number, number]) => changed(new Date(...d).getTime(), now);
    expect(at(2026, 11, 23, 10)).toMatch(/10:00/);
    expect([at(2026, 11, 22, 23), at(2026, 11, 7, 9), at(2025, 11, 7, 9)]).toEqual(['yesterday', 'Dec 7', 'Dec 7, 2025']);
  });
});
