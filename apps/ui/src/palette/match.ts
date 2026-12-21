// Fuzzy matching for the command palette (FEATURES §5 "Command palette").

const isWordChar = (char: string | undefined) => char !== undefined && /[a-z0-9]/.test(char);

/**
 * How well `query` matches `text`, or `null` when its letters do not appear
 * in order. Runs of letters and letters that start a word score higher, and
 * a later start scores lower.
 */
export function score(query: string, text: string): number | null {
  const wanted = query.toLowerCase().replace(/\s+/g, "");
  const haystack = text.toLowerCase();
  let total = 0;
  let from = 0;
  let previous = -2;
  for (const char of wanted) {
    const at = haystack.indexOf(char, from);
    if (at < 0) {
      return null;
    }
    total += 1 + (at === previous + 1 ? 3 : 0) + (isWordChar(haystack[at - 1]) ? 0 : 5) - (previous < 0 ? at * 0.1 : 0);
    previous = at;
    from = at + 1;
  }
  return total;
}

/** The items that match, best first; ties keep their order. Each item matches on any of its texts. */
export function rank<T>(items: readonly T[], query: string, texts: (item: T) => readonly string[]): T[] {
  const scored = items.flatMap((item, order) => {
    const best = texts(item).map((text) => score(query, text)).filter((value): value is number => value !== null);
    return best.length === 0 ? [] : [{ item, order, best: Math.max(...best) }];
  });
  return scored.sort((left, right) => right.best - left.best || left.order - right.order).map(({ item }) => item);
}
