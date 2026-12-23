// The Markdown agents answer with, as HTML. Everything is escaped first and only the tags
// written here come out: an answer can carry whatever the files it read say. Notes also use a few
// tags of their own (<small>, <br>…), as Obsidian shows them: those come back, bare and in pairs.
import { esc } from './format';

/** What a note can link to that is not another note. */
const FILE = /\.(png|jpe?g|gif|svg|webp|bmp|pdf|mp3|m4a|wav|ogg|mp4|mov|webm|canvas|base|docx?|xlsx?|pptx?)$/i;

/** The tags a note may use to format its text, without anything inside them. */
const TAGS = ['small', 'sub', 'sup', 'mark', 'kbd', 'u', 'b', 'strong', 'i', 'em', 's', 'del'].map(
  (tag) => [new RegExp(`&lt;${tag}&gt;(.*?)&lt;/${tag}&gt;`, 'gi'), `<${tag}>$1</${tag}>`] as const,
);
const ownTags = (html: string): string =>
  html.includes('&lt;') ? TAGS.reduce((s, [re, to]) => s.replace(re, to), html.replace(/&lt;br ?\/?&gt;/gi, '<br>')) : html;

/** Text of one line: `code`, **bold**, *italics*, ~~struck~~, [links](…), [[notes]] and bare addresses. */
function inline(raw: string): string {
  // What must not be formatted again is put aside and comes back at the end.
  const kept: string[] = [];
  const keep = (html: string) => `\uE000${kept.push(html) - 1}\uE000`;
  const web = (url: string, label: string) => keep(`<a href="${esc(url)}" title="${esc(url)}">${label}</a>`);
  const text = raw
    .replaceAll('\uE000', '')
    .replace(/(`+)(.+?)\1(?!`)/g, (_, __, code: string) => keep(`<code>${esc(code.trim())}</code>`))
    .replace(
      /!?\[\[([^[\]|#]*)(#[^[\]|]*)?(?:\|([^[\]]*))?\]\]/g,
      (_, name: string, part: string | undefined, alias: string | undefined) => {
        const label = esc(alias || name + (part ?? '').replace('#', name ? ' › ' : ''));
        const to = name.trim();
        return keep(
          !to || FILE.test(to) ? `<code>${label}</code>` : `<button type="button" class="note" data-note="${esc(to)}">${label}</button>`,
        );
      },
    )
    .replace(/!?\[([^\]]+)\]\(<?([^\s<>()]+(?:\([^\s()]*\)[^\s<>()]*)*)>?(?:\s+"[^"]*")?\)/g, (_, label: string, url: string) =>
      // A file of the project (Codex and Antigravity link them): its name, with the path on hover.
      /^https?:\/\//i.test(url) ? web(url, esc(label)) : keep(`<code title="${esc(url)}">${esc(label.replaceAll('`', ''))}</code>`),
    )
    .replace(/https?:\/\/[^\s<>"'`\uE000]+[^\s<>"'`\uE000.,;:!?)\]*_]/g, (url) => web(url, esc(url)));
  return ownTags(esc(text))
    .replace(/\*\*(?=\S)(.+?)(?<=\S)\*\*/g, '<b>$1</b>')
    .replace(/(^|[^\w*])\*(?=[^\s*])([^*]+?)(?<=\S)\*(?![\w*])/g, '$1<i>$2</i>')
    .replace(/(^|[^\w])_(?=[^\s_])([^_]+?)(?<=\S)_(?!\w)/g, '$1<i>$2</i>')
    .replace(/~~(?=\S)(.+?)(?<=\S)~~/g, '<s>$1</s>')
    .replace(/\uE000(\d+)\uE000/g, (_, i: string) => kept[Number(i)] ?? '')
    .replace(/\uE000(\d+)\uE000/g, (_, i: string) => kept[Number(i)] ?? '');
}

const FENCE = /^\s*(`{3,}|~{3,})\s*([\w+#.-]*)/;
const ITEM = /^(\s*)([-*+]|\d{1,9}[.)])\s+(.*)$/;
const HEAD = /^(#{1,6})\s+(.*?)\s*#*$/;
const RULE = /^\s*([-*_])(?:\s*\1){2,}\s*$/;
const SPLIT = /^\s*\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*)*\|?\s*$/;

const cells = (line: string): string[] =>
  line
    .trim()
    .replace(/^\||(?<!\\)\|$/g, '')
    .split(/(?<!\\)\|/)
    .map((c) => c.trim().replaceAll('\\|', '|'));

/** What goes in an item of a list, from its line in the text and what it says. */
export type Item = (line: number, text: string) => string;

/** What an item says, with its box if it is a task. */
export function itemText(raw: string, box = 'disabled'): string {
  const task = /^\[([ xX])\]\s+/.exec(raw);
  const text = raw
    .slice(task?.[0].length ?? 0)
    .split('\n')
    .map(inline)
    .join('<br>');
  return task ? `<input type="checkbox" ${box}${task[1] === ' ' ? '' : ' checked'} /> ${text}` : text;
}

interface Entry {
  line: number;
  indent: number;
  ordered: boolean;
  start: number;
  text: string;
}

/**
 * Nested lists from the items' indentation. The numbers shown are the ones written, in whatever
 * order: an answer about points 11 and 13 of a list says those, and one that has moved keeps its
 * own. Unless they are all the same, which is how some write a list to be numbered by itself.
 */
function list(items: Entry[], item: Item): string {
  const base = items[0]?.indent ?? 0;
  // Each item with the ones inside it; numbers and bullets make separate lists.
  const runs: { it: Entry; inside: Entry[] }[][] = [];
  for (let i = 0; i < items.length;) {
    const it = items[i];
    if (!it) break;
    let j = i + 1;
    while ((items[j]?.indent ?? -1) > base) j++;
    const run = runs.at(-1);
    const one = { it, inside: items.slice(i + 1, j) };
    if (run?.[0]?.it.ordered === it.ordered) run.push(one);
    else runs.push([one]);
    i = j;
  }
  return runs
    .map((run) => {
      const { ordered = false, start = 1 } = run[0]?.it ?? {};
      const tag = ordered ? 'ol' : 'ul';
      const own = ordered && run.some(({ it }) => it.start !== start);
      let next = start;
      const html = run.map(({ it, inside }) => {
        const value = own && it.start !== next ? ` value="${it.start}"` : '';
        next = (own ? it.start : next) + 1;
        return `<li${value}>${item(it.line, it.text)}${list(inside, item)}</li>`;
      });
      return `<${tag}${ordered && start !== 1 ? ` start="${start}"` : ''}>${html.join('')}</${tag}>`;
    })
    .join('');
}

/** `levels`: each heading says its own, for a text as long as a note. */
export function markdown(
  src: string,
  { item = (_, text) => itemText(text), levels = false }: { item?: Item; levels?: boolean } = {},
): string {
  const lines = src.replace(/\r\n?/g, '\n').split('\n');
  const at = (i: number) => lines[i] ?? '';
  const out: string[] = [];
  let para: string[] = [];
  const flush = () => {
    if (para.length) out.push(`<p>${para.map((l) => inline(l.trim())).join('<br>')}</p>`);
    para = [];
  };
  for (let i = 0; i < lines.length; i++) {
    const line = at(i);
    const fence = FENCE.exec(line);
    if (fence) {
      flush();
      const mark = fence[1] ?? '```';
      const code: string[] = [];
      // Without its closing line (an answer still being written) it goes to the end.
      while (++i < lines.length && !(at(i).trim().startsWith(mark) && !at(i).trim().slice(mark.length).trim())) code.push(at(i));
      out.push(`<pre><code>${esc(code.join('\n'))}</code></pre>`);
      continue;
    }
    if (!line.trim()) {
      flush();
      continue;
    }
    const head = HEAD.exec(line);
    if (head) {
      flush();
      out.push(`<h4${levels ? ` class="h${head[1]?.length ?? 1}"` : ''}>${inline(head[2] ?? '')}</h4>`);
      continue;
    }
    if (RULE.test(line)) {
      flush();
      out.push('<hr>');
      continue;
    }
    if (line.includes('|') && at(i + 1).includes('-') && SPLIT.test(at(i + 1)) && cells(line).length === cells(at(i + 1)).length) {
      flush();
      const row = (l: string, tag: string) =>
        `<tr>${cells(l)
          .map((c) => `<${tag}>${inline(c)}</${tag}>`)
          .join('')}</tr>`;
      const h = row(line, 'th');
      const body: string[] = [];
      for (i += 2; i < lines.length && at(i).includes('|') && at(i).trim(); i++) body.push(row(at(i), 'td'));
      i--;
      out.push(`<div class="tbl"><table><thead>${h}</thead><tbody>${body.join('')}</tbody></table></div>`);
      continue;
    }
    if (/^\s*>/.test(line)) {
      flush();
      const quote: string[] = [];
      for (; i < lines.length && /^\s*>/.test(at(i)); i++) quote.push(at(i).replace(/^\s*>\s?/, ''));
      i--;
      // The boxes of Obsidian: "[!info] Title".
      quote[0] = (quote[0] ?? '').replace(/^\[!\w+\][+-]?\s*(.*)$/, (_, title: string) => (title ? `**${title}**` : ''));
      out.push(`<blockquote>${markdown(quote.join('\n'))}</blockquote>`);
      continue;
    }
    if (ITEM.test(line)) {
      flush();
      const items: Entry[] = [];
      for (; i < lines.length; i++) {
        const m = ITEM.exec(at(i));
        const prev = items[items.length - 1];
        if (m) {
          const mark = m[2] ?? '-';
          items.push({ line: i, indent: (m[1] ?? '').length, ordered: /\d/.test(mark), start: parseInt(mark, 10) || 1, text: m[3] ?? '' });
        } else if (prev && at(i).trim() && /^\s/.test(at(i)) && !FENCE.test(at(i))) prev.text += `\n${at(i).trim()}`;
        else if (!at(i).trim() && ITEM.test(at(i + 1))) continue;
        else break;
      }
      i--;
      out.push(list(items, item));
      continue;
    }
    para.push(line);
  }
  flush();
  return out.join('');
}
