// Fuzzy search of the project launcher.

/** Fuzzy match of `q` (lower case, no spaces) in `text`: a score and the matched positions. */
export function match(q: string, text: string): { score: number; hits: number[] } | null {
  const s = text.toLowerCase();
  let score = 0;
  let from = 0;
  let last = -2;
  const hits: number[] = [];
  for (const ch of q) {
    const i = s.indexOf(ch, from);
    if (i < 0) return null;
    score += (i === last + 1 ? 3 : 0) + (i === 0 || /[\s\\/_.-]/.test(s[i - 1] ?? '') ? 2 : 0) - Math.min(i - from, 5) * 0.1;
    hits.push(i);
    last = i;
    from = i + 1;
  }
  return { score, hits };
}
