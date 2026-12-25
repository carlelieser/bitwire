// The text carries no direction marks; the page sets each value in its own direction run, so copied text is clean.

// Fluent's isolates, which `useIsolating` puts around each placed value.
const OPEN = "\u2068";
const CLOSE = "\u2069";

const DIRECTION_MARKS = /[\u200E\u200F\u2066-\u2069]/gu;

export interface SentencePart {
  readonly text: string;
  readonly isValue: boolean;
}

/** `toString` is the text with no direction marks. */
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

export type Words = string | Sentence;

export function plain(words: Words): string {
  return typeof words === "string" ? words : words.text;
}

export function withoutMarks(text: string): string {
  return text.replace(DIRECTION_MARKS, "");
}

/** What is between a pair of isolates is a value; the isolates themselves are dropped. */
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

/** Text that is not the app's, such as a plugin's own message, is all one value with its own direction run. */
export function valueRun(text: string): Sentence {
  return new Sentence([{ text, isValue: true }]);
}

export function joinWords(...words: readonly Words[]): Words {
  if (words.every((each) => typeof each === "string")) {
    return words.join(" ");
  }
  const runs = words.map((each) => (typeof each === "string" ? [{ text: each, isValue: false }] : each.parts));
  return new Sentence(runs.flatMap((parts, index) => (index === 0 ? parts : [{ text: " ", isValue: false }, ...parts])));
}
