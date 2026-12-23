import { describe, expect, it } from 'vitest';

import { markdown } from './markdown';

const dom = (src: string) => {
  const d = document.createElement('div');
  d.innerHTML = markdown(src);
  return d;
};

describe('markdown', () => {
  it('formats text, code and headings', () => {
    expect(markdown('Uses **Tauri** and *Vite*, see `ui/src/main.ts`.')).toBe(
      '<p>Uses <b>Tauri</b> and <i>Vite</i>, see <code>ui/src/main.ts</code>.</p>',
    );
    expect(markdown('## Title\ntext\nmore\n\nother')).toBe('<h4>Title</h4><p>text<br>more</p><p>other</p>');
    expect(markdown('**`a.ts`** and `**not bold**`')).toBe('<p><b><code>a.ts</code></b> and <code>**not bold**</code></p>');
  });

  it('leaves names with underscores and lone asterisks alone', () => {
    expect(markdown('set CLAUDE_CONFIG_DIR and 2 * 3 * 4')).toBe('<p>set CLAUDE_CONFIG_DIR and 2 * 3 * 4</p>');
  });

  it('keeps code blocks as they are, also while they are being written', () => {
    expect(markdown('```ts\nconst a = "<b>**x**";\n\n- no\n```\nend')).toBe(
      '<pre><code>const a = &quot;&lt;b&gt;**x**&quot;;\n\n- no</code></pre><p>end</p>',
    );
    expect(markdown('```\nhalf')).toBe('<pre><code>half</code></pre>');
  });

  it('names notes as links to them, and files as what they are', () => {
    const d = dom('see [[Work/Garden plan|the plan]], [[Shop#Prices]] and ![[photo.png]] `[[no]]`');
    expect([...d.querySelectorAll<HTMLElement>('.note')].map((b) => [b.dataset.note, b.textContent])).toEqual([
      ['Work/Garden plan', 'the plan'],
      ['Shop', 'Shop › Prices'],
    ]);
    expect([...d.querySelectorAll('code')].map((c) => c.textContent)).toEqual(['photo.png', '[[no]]']);
    expect(dom('[["><img src=x>]]').querySelector('img')).toBeNull();
  });

  it('names the boxes of Obsidian by their title', () => {
    expect(markdown('> [!info]- How it works\n> - a')).toBe('<blockquote><p><b>How it works</b></p><ul><li>a</li></ul></blockquote>');
    expect(markdown('> [!note]\n> text')).toBe('<blockquote><p>text</p></blockquote>');
  });

  it('draws the box of a task', () => {
    const boxes = [...dom('- [ ] pay\n- [x] ship\n- [link](https://a.b)').querySelectorAll('input')];
    expect(boxes.map((b) => [b.checked, b.disabled])).toEqual([
      [false, true],
      [true, true],
    ]);
  });

  it('says of each item its line in the text', () => {
    const at: [number, string][] = [];
    markdown('text\n- a\n  more\n\n  1. b\n```\n- no\n```\n- c', { item: (line, text) => (at.push([line, text]), '') });
    expect(at.sort((a, b) => a[0] - b[0])).toEqual([
      [1, 'a\nmore'],
      [4, 'b'],
      [8, 'c'],
    ]);
  });

  it('nests lists and numbers them', () => {
    const d = dom('1. one\n   - in\n   - in2\n2. two\n\nafter');
    expect(d.querySelectorAll('ol > li')).toHaveLength(2);
    expect(d.querySelectorAll('ol > li:first-child > ul > li')).toHaveLength(2);
    expect(d.querySelector('p')?.textContent).toBe('after');
    expect(dom('3. three').querySelector('ol')?.getAttribute('start')).toBe('3');
    // The numbers written are the ones shown, unless they are all the same.
    const values = (src: string) => [...dom(src).querySelectorAll('li')].map((li) => li.getAttribute('value'));
    expect(values('11. a\n\n13. b\n14. c\n20. d')).toEqual([null, '13', null, '20']);
    expect(values('1. a\n1. b\n1. c')).toEqual([null, null, null]);
    expect(values('1. a\n19. b\n2. c\n3. d')).toEqual([null, '19', '2', null]);
    expect([...dom('1. a\n- b\n2. c').children].map((x) => x.outerHTML)).toEqual([
      '<ol><li>a</li></ol>',
      '<ul><li>b</li></ul>',
      '<ol start="2"><li>c</li></ol>',
    ]);
  });

  it('draws tables, with escaped bars', () => {
    const d = dom('| A | B |\n|---|:-:|\n| `x` | a \\| b |\n| 1 | 2 |\n\nend');
    expect([...d.querySelectorAll('th')].map((x) => x.textContent)).toEqual(['A', 'B']);
    expect([...d.querySelectorAll('td')].map((x) => x.textContent)).toEqual(['x', 'a | b', '1', '2']);
    expect(d.querySelector('p')?.textContent).toBe('end');
  });

  it('links the web and only names files', () => {
    const d = dom('[docs](https://a.b/c_d_e) https://x.y/z. [main.ts](file:///C:/p/main.ts#L5) [m](C:/p/m.ts)');
    expect([...d.querySelectorAll('a')].map((a) => a.getAttribute('href'))).toEqual(['https://a.b/c_d_e', 'https://x.y/z']);
    expect([...d.querySelectorAll('code')].map((c) => [c.textContent, c.title])).toEqual([
      ['main.ts', 'file:///C:/p/main.ts#L5'],
      ['m', 'C:/p/m.ts'],
    ]);
  });

  it('formats with the tags of the notes, only bare and in pairs', () => {
    expect(markdown('<small>From: a/B_c_d.md (line 3)</small>')).toBe('<p><small>From: a/B_c_d.md (line 3)</small></p>');
    expect(markdown('H<sub>2</sub>O<br/><b><i>x</i></b> <small>**y**</small>')).toBe(
      '<p>H<sub>2</sub>O<br><b><i>x</i></b> <small><b>y</b></small></p>',
    );
    // Left open it would go on in the rest of the note, and in code it is code.
    for (const src of ['a <small>b', '</small> a', '<small class=x>b</small>', '`<small>b</small>`', '<script>b</script>'])
      expect(dom(src).querySelector('small, script'), src).toBeNull();
  });

  it('never lets HTML through', () => {
    for (const src of [
      '<img src=x onerror=alert(1)>',
      '[x](javascript:alert(1))',
      '[a](https://a.b/"onmouseover="alert(1))',
      '`<script>alert(1)</script>`',
      '| <b onclick=x>h</b> | b |\n|---|---|\n| <iframe> | c |',
      '> <svg onload=alert(1)>',
      '- <object data=x>',
      'a \uE0000\uE000 `b`',
      '# <style>*{}</style>',
      '<small><img src=x></small>',
      '<b><script>x</script></b>',
    ]) {
      const d = dom(src);
      expect(d.querySelector('img, script, iframe, svg, object, style'), src).toBeNull();
      for (const e of d.querySelectorAll('*')) {
        for (const a of e.attributes) {
          expect(['href', 'title', 'class', 'start'], `${src}: ${a.name}`).toContain(a.name);
          if (a.name === 'href') expect(a.value).toMatch(/^https?:\/\//);
        }
      }
    }
  });
});
