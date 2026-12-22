// The Markdown agents answer with, as HTML. Everything is escaped first and only the tags
// written here come out: an answer can carry whatever the files it read say.
import { esc } from './format';

/** Text of one line: `code`, **bold**, *italics*, ~~struck~~, [links](…) and bare addresses. */
function inline(raw: string): string {
  // What must not be formatted again is put aside and comes back at the end.
  const kept: string[] = [];
  const keep = (html: string) => `\uE000${kept.push(html) - 1}\uE000`;
  const web = (url: string, label: string) => keep(`<a href="${esc(url)}" title="${esc(url)}">${label}</a>`);
  const text = raw
    .replaceAll('\uE000', '')
    .replace(/(`+)(.+?)\1(?!`)/g, (_, __, code: string) => keep(`<code>${esc(code.trim())}</code>`))
    .replace(/!?\[([^\]]+)\]\(<?([^\s<>()]+(?:\([^\s()]*\)[^\s<>()]*)*)>?(?:\s+"[^"]*")?\)/g, (_, label: string, url: string) =>
      // A file of the project (Codex and Antigravity link them): its name, with the path on hover.
      /^https?:\/\//i.test(url) ? web(url, esc(label)) : keep(`<code title="${esc(url)}">${esc(label.replaceAll('`', ''))}</code>`),
    )
    .replace(/https?:\/\/[^\s<>"'`\uE000]+[^\s<>"'`\uE000.,;:!?)\]*_]/g, (url) => web(url, esc(url)));
  return esc(text)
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

/** Nested lists from the items' indentation. */
function list(items: { indent: number; ordered: boolean; start: number; text: string }[]): string {
  const first = items[0];
  if (!first) return '';
  const tag = first.ordered ? 'ol' : 'ul';
  let html = '';
  for (let i = 0; i < items.length;) {
    const it = items[i];
    if (!it) break;
    let j = i + 1;
    while ((items[j]?.indent ?? -1) > first.indent) j++;
    html += `<li>${it.text.split('\n').map(inline).join('<br>')}${list(items.slice(i + 1, j))}</li>`;
    i = j;
  }
  return `<${tag}${first.ordered && first.start !== 1 ? ` start="${first.start}"` : ''}>${html}</${tag}>`;
}

export function markdown(src: string): string {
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
      out.push(`<h4>${inline(head[2] ?? '')}</h4>`);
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
      out.push(`<blockquote>${markdown(quote.join('\n'))}</blockquote>`);
      continue;
    }
    if (ITEM.test(line)) {
      flush();
      const items: Parameters<typeof list>[0] = [];
      for (; i < lines.length; i++) {
        const m = ITEM.exec(at(i));
        const prev = items[items.length - 1];
        if (m) {
          const mark = m[2] ?? '-';
          items.push({ indent: (m[1] ?? '').length, ordered: /\d/.test(mark), start: parseInt(mark, 10) || 1, text: m[3] ?? '' });
        } else if (prev && at(i).trim() && /^\s/.test(at(i)) && !FENCE.test(at(i))) prev.text += `\n${at(i).trim()}`;
        else if (!at(i).trim() && ITEM.test(at(i + 1))) continue;
        else break;
      }
      i--;
      out.push(list(items));
      continue;
    }
    para.push(line);
  }
  flush();
  return out.join('');
}
