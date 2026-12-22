// The engine's search words (FEATURES F-3.4, bw_core::search) for the fake
// engine. Approximate: the browser's Unicode tables and case mapping are not
// the engine's, and a punycode host stays in ASCII.

const ACCENTS = /[\u0300-\u036F\u1AB0-\u1AFF\u1DC0-\u1DFF\u20D0-\u20FF\uFE20-\uFE2F\u0591-\u05C7\u064B-\u065F\u0670]/u;
const MARK = /\p{M}/u;
const NOT_WORD = /[^\p{L}\p{N}\p{M}]+/u;
const UNSPACED =
  /[\u0E00-\u0EFF\u1000-\u109F\u1780-\u17FF\u2E80-\u2FDF\u3005-\u3007\u3021-\u3029\u3038-\u303C\u3040-\u30FF\u31F0-\u31FF\u3400-\u4DBF\u4E00-\u9FFF\uF900-\uFAFF\uAA60-\uAA7F\u{20000}-\u{3FFFF}]/u;
const LETTER_FOLDS: Readonly<Record<string, string>> = { ı: "i", ς: "σ", ß: "ss", ł: "l", ø: "o", đ: "d", ħ: "h", ŧ: "t" };

export const MAX_QUERY_BYTES = 1_024;
export const MAX_QUERY_WORDS = 16;

export function folded(text: string): string {
  let lowered = "";
  for (const character of text.normalize("NFKD")) {
    for (const lower of character.toLowerCase()) {
      const isDropped = MARK.test(lower) && ACCENTS.test(lower);
      lowered += LETTER_FOLDS[lower] ?? (isDropped ? "" : lower);
    }
  }
  return lowered.normalize("NFC");
}

/** A run's letters, each with the marks after it. */
function letters(run: string): string[] {
  const found: string[] = [];
  for (const character of run) {
    const isJoined = found.length > 0 && MARK.test(character);
    if (isJoined) {
      found[found.length - 1] += character;
    } else {
      found.push(character);
    }
  }
  return found;
}

function grams(stretch: readonly string[]): string[] {
  const pairs = stretch.slice(1).map((letter, index) => `${stretch[index] ?? ""}${letter}`);
  return [...pairs, ...stretch.slice(-1)];
}

function runWords(run: string): string[] {
  const words: string[] = [];
  let stretch: string[] = [];
  const flush = (): void => {
    const first = stretch[0];
    if (first !== undefined) {
      words.push(...(UNSPACED.test(first) ? grams(stretch) : [stretch.join("")]));
    }
    stretch = [];
  };
  for (const letter of letters(run)) {
    const first = stretch[0];
    const isSameScript = first === undefined || UNSPACED.test(first) === UNSPACED.test(letter);
    if (!isSameScript) {
      flush();
    }
    stretch.push(letter);
  }
  flush();
  return words;
}

/** Each word once, without the words that start another. */
function distinct(words: string[]): string[] {
  const sorted = [...new Set(words)].sort().reverse();
  const kept: string[] = [];
  for (const word of sorted) {
    const longer = kept.at(-1);
    const isCovered = longer !== undefined && longer.startsWith(word);
    if (!isCovered) {
      kept.push(word);
    }
  }
  return kept.reverse();
}

export function searchWords(text: string): string[] {
  const runs = folded(text).split(NOT_WORD).filter((run) => run !== "");
  return distinct(runs.flatMap(runWords));
}

function decoded(text: string): string {
  const decoder = new TextDecoder();
  return text.replace(/(?:%[0-9A-Fa-f]{2})+/g, (run) => decoder.decode(Uint8Array.from(run.slice(1).split("%"), (hex) => Number.parseInt(hex, 16))));
}

/** A URL or magnet link decoded, or a file's path as it is. */
function inputText(input: string): string {
  const isLink = /^[a-z][a-z0-9+.-]*:\/\//i.test(input) || input.startsWith("magnet:");
  if (!isLink) {
    return input;
  }
  return decoded(input);
}

export function jobWords(name: string, input: string): string[] {
  return searchWords(`${name} ${inputText(input)}`);
}
