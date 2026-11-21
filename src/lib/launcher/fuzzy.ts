// Small fzf-style scorer for a few hundred launcher items: exact > prefix > word prefix >
// initials ("vsc" → Visual Studio Code) > substring > in-order subsequence. -1 = no match.

const WORD = /[\s\-_.()&+/]+/;

export function score(query: string, text: string): number {
  const q = query.trim().toLowerCase();
  if (!q) return 0;
  const t = text.toLowerCase();
  if (t === q) return 1000;
  if (t.startsWith(q)) return 900 - t.length * 0.5;
  const words = t.split(WORD).filter(Boolean);
  if (words.some((w) => w.startsWith(q))) return 800 - t.length * 0.5;
  // Camel humps count as word starts too ("GitKraken" → "gk").
  const initials = text
    .split(WORD)
    .filter(Boolean)
    .map((w) => w[0] + (w.slice(1).match(/[A-Z]/g) ?? []).join(""))
    .join("")
    .toLowerCase();
  if (initials.startsWith(q)) return 700 - t.length * 0.5;
  const at = t.indexOf(q);
  if (at >= 0) return 600 - at - t.length * 0.1;
  let from = 0, gaps = 0, last = -1;
  for (const ch of q) {
    if (ch === " ") continue;
    const found = t.indexOf(ch, from);
    if (found < 0) return -1;
    if (last >= 0) gaps += found - last - 1;
    last = found;
    from = found + 1;
  }
  return Math.max(1, 400 - gaps * 6 - t.length * 0.1);
}

/** Every space-separated term must match; the item scores its weakest term. */
export function scoreAll(query: string, ...fields: (string | undefined)[]): number {
  const terms = query.trim().split(/\s+/).filter(Boolean);
  if (!terms.length) return 0;
  const whole = Math.max(...fields.map((f) => (f ? score(query, f) : -1)));
  if (whole >= 0) return whole + 50;
  let worst = Infinity;
  for (const term of terms) {
    const best = Math.max(...fields.map((f) => (f ? score(term, f) : -1)));
    if (best < 0) return -1;
    worst = Math.min(worst, best);
  }
  return worst;
}

export type Use = { count: number; last: number };

/** Frecency bonus from the launch history. */
export function boost(use: Use | undefined): number {
  if (!use) return 0;
  const ageDays = (Date.now() / 1000 - use.last) / 86_400;
  const recency = ageDays < 1 ? 40 : ageDays < 7 ? 20 : ageDays < 30 ? 8 : 0;
  return Math.log2(use.count + 1) * 30 + recency;
}
