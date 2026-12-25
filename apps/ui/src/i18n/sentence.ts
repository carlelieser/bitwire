// A catalogue sentence with its values kept apart (P-125 item 3). The text
// carries no direction marks; the page sets each value in its own direction
// run with an isolating element, so copied text is clean.

/** Fluent's FIRST STRONG ISOLATE and POP DIRECTIONAL ISOLATE, which `useIsolating` puts around each placed value. */
const OPEN = "\u2068";
const CLOSE = "\u2069";

/** Every invisible direction mark: the embeddings, overrides and isolates (U+2066 to U+2069) and the left and right marks (U+200E, U+200F). */
const DIRECTION_MARKS = /[\u200E\u200F\u2066-\u2069]/gu;

/** A run of a sentence: fixed text, or a value placed in it. */
export interface SentencePart {
  readonly text: string;
  readonly isValue: boolean;
}

/** The words of a message with the values placed in it; `toString` is the clean text. */
export class Sentence {
  readonly parts: readonly SentencePart[];

  constructor(parts: readonly SentencePart[]) {
    this.parts = parts;
  }

  get text(): string {
    return this.parts.map((part) => part.text).join("");
  }

  toString(): string {
    return this.text;
  }
}

/** Text a screen shows: plain, or a sentence whose values keep their direction runs. */
export type Words = string | Sentence;

/** The text of `words`, with no direction marks. */
export function plain(words: Words): string {
  return typeof words === "string" ? words : words.text;
}

/** `text` without any direction mark. */
export function withoutMarks(text: string): string {
  return text.replace(DIRECTION_MARKS, "");
}

/** The sentence in Fluent's isolated output: what is between a pair of isolates is a value, and the isolates themselves are left out. */
export function sentenceFromIsolated(isolated: string): Sentence {
  const parts: SentencePart[] = [];
  let depth = 0;
  let run = "";
  const end = (isValue: boolean) => {
    if (run !== "") {
      parts.push({ text: run, isValue });
    }
    run = "";
  };
  for (const char of isolated) {
    if (char === OPEN) {
      if (depth === 0) end(false);
      depth += 1;
    } else if (char === CLOSE && depth > 0) {
      depth -= 1;
      if (depth === 0) end(true);
    } else if (char !== CLOSE) {
      run += char;
    }
  }
  end(depth > 0);
  return new Sentence(parts);
}

/** Text that stands alone but is not the app's, as a plugin's own message: all of it is one value, so the page sets it in a direction run of its own. */
export function valueRun(text: string): Sentence {
  return new Sentence([{ text, isValue: true }]);
}

/** The words one after another with a space between, each value still apart; plain text when none is a sentence. */
export function joinWords(...words: readonly Words[]): Words {
  if (words.every((each) => typeof each === "string")) {
    return words.join(" ");
  }
  const runs = words.map((each) => (typeof each === "string" ? [{ text: each, isValue: false }] : each.parts));
  return new Sentence(runs.flatMap((parts, index) => (index === 0 ? parts : [{ text: " ", isValue: false }, ...parts])));
}
