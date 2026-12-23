// `pattern` and `keyPattern` (PLUGINS §7.2): a small language of its own,
// written out in PLUGINS §7.5, that both sides run in linear time. It reads
// like a regular expression but is not one: anything outside its grammar is
// refused rather than read as a regular expression would read it.

export const MAX_PATTERN_CHARS = 256;
const MAX_REPEAT = 1_000;

/** Code point ranges, inclusive; `isNegated` matches what is outside them. */
export interface CharClass {
  ranges: [number, number][];
  isNegated: boolean;
}

export type PatternNode =
  | { kind: "class"; chars: CharClass }
  | { kind: "start" }
  | { kind: "end" }
  | { kind: "concat"; items: PatternNode[] }
  | { kind: "alt"; items: PatternNode[] }
  | { kind: "repeat"; item: PatternNode; min: number; max?: number };

const DIGIT: [number, number][] = [[48, 57]];
const WORD: [number, number][] = [[48, 57], [65, 90], [95, 95], [97, 122]];
const SPACE: [number, number][] = [[9, 13], [32, 32]];
const SHORTHANDS: Readonly<Record<string, CharClass>> = {
  d: { ranges: DIGIT, isNegated: false },
  D: { ranges: DIGIT, isNegated: true },
  w: { ranges: WORD, isNegated: false },
  W: { ranges: WORD, isNegated: true },
  s: { ranges: SPACE, isNegated: false },
  S: { ranges: SPACE, isNegated: true },
};
const ESCAPED: Readonly<Record<string, string>> = { n: "\n", r: "\r", t: "\t" };
const ANY_BUT_NEWLINE: CharClass = { ranges: [[10, 10]], isNegated: true };
const LITERAL_ESCAPE = /^[\\^$.|?*+()[\]{}/-]$/;
/** Characters that stand for themselves only when escaped. */
const SPECIAL = /^[\\^$.|?*+()[\]{}]$/;

const single = (char: string): CharClass => {
  const point = char.codePointAt(0) ?? 0;
  return { ranges: [[point, point]], isNegated: false };
};

class Refused extends Error {}

/** Reads the pattern one rule at a time; throws `Refused` outside the subset. */
class PatternReader {
  private at = 0;
  private readonly chars: string[];

  constructor(source: string) {
    this.chars = [...source];
  }

  private peek(): string | undefined {
    return this.chars[this.at];
  }

  private take(): string {
    const char = this.chars[this.at];
    if (char === undefined) {
      throw new Refused();
    }
    this.at += 1;
    return char;
  }

  whole(): PatternNode {
    const node = this.alt();
    if (this.at !== this.chars.length) {
      throw new Refused();
    }
    return node;
  }

  private alt(): PatternNode {
    const items = [this.concat()];
    while (this.peek() === "|") {
      this.take();
      items.push(this.concat());
    }
    return items.length === 1 ? (items[0] as PatternNode) : { kind: "alt", items };
  }

  private concat(): PatternNode {
    const items: PatternNode[] = [];
    for (let next = this.peek(); next !== undefined && next !== "|" && next !== ")"; next = this.peek()) {
      items.push(this.quantified(this.atom()));
    }
    return { kind: "concat", items };
  }

  private atom(): PatternNode {
    const char = this.take();
    switch (char) {
      case "(":
        return this.group();
      case "[":
        return { kind: "class", chars: this.charClass() };
      case ".":
        return { kind: "class", chars: ANY_BUT_NEWLINE };
      case "^":
        return { kind: "start" };
      case "$":
        return { kind: "end" };
      case "\\":
        return { kind: "class", chars: this.escape() };
    }
    if (SPECIAL.test(char)) {
      throw new Refused();
    }
    return { kind: "class", chars: single(char) };
  }

  private group(): PatternNode {
    if (this.peek() === "?") {
      this.take();
      if (this.take() !== ":") {
        throw new Refused();
      }
    }
    const inner = this.alt();
    if (this.take() !== ")") {
      throw new Refused();
    }
    return inner;
  }

  private escape(): CharClass {
    const shorthand = SHORTHANDS[this.peek() ?? ""];
    if (shorthand !== undefined) {
      this.take();
      return shorthand;
    }
    return single(this.escapedChar());
  }

  /** `\n \r \t`, or an escaped punctuation character standing for itself. */
  private escapedChar(): string {
    const char = this.take();
    const escaped = ESCAPED[char];
    if (escaped === undefined && !LITERAL_ESCAPE.test(char)) {
      throw new Refused();
    }
    return escaped ?? char;
  }

  /** One character of a class; an unescaped `-` stands for itself only first or last. */
  private classChar(isFirst: boolean): number {
    const char = this.take();
    const isLast = this.peek() === "]";
    if (char === "-" && !isFirst && !isLast) {
      throw new Refused();
    }
    return (char === "\\" ? this.escapedChar() : char).codePointAt(0) ?? 0;
  }

  /** `[]` and `[^]` are refused, and so is a `]` first: write `\]`. */
  private charClass(): CharClass {
    const isNegated = this.peek() === "^";
    this.at += isNegated ? 1 : 0;
    if (this.peek() === "]") {
      throw new Refused();
    }
    const ranges: [number, number][] = [];
    while (this.peek() !== "]") {
      const shorthand = this.peek() === "\\" ? SHORTHANDS[this.chars[this.at + 1] ?? ""] : undefined;
      if (shorthand !== undefined) {
        this.at += 2;
        ranges.push(...this.positive(shorthand));
        continue;
      }
      ranges.push(this.range(ranges.length === 0));
    }
    this.take();
    return { ranges, isNegated };
  }

  /** A negated shorthand inside a class would need set difference, which the subset leaves out. */
  private positive(shorthand: CharClass): [number, number][] {
    if (shorthand.isNegated) {
      throw new Refused();
    }
    return shorthand.ranges;
  }

  private range(isFirst: boolean): [number, number] {
    const low = this.classChar(isFirst);
    const isRange = this.peek() === "-" && this.chars[this.at + 1] !== "]";
    if (!isRange) {
      return [low, low];
    }
    this.take();
    if (this.peek() === "-") {
      throw new Refused();
    }
    const high = this.classChar(false);
    if (high < low) {
      throw new Refused();
    }
    return [low, high];
  }

  private quantified(item: PatternNode): PatternNode {
    const char = this.peek();
    const bounds = char === "{" ? this.counted() : { "*": { min: 0 }, "+": { min: 1 }, "?": { min: 0, max: 1 } }[char ?? ""];
    if (bounds === undefined) {
      return item;
    }
    if (item.kind === "start" || item.kind === "end") {
      throw new Refused();
    }
    this.at += char === "{" ? 0 : 1;
    if (this.peek() === "?") {
      this.take();
    }
    return { kind: "repeat", item, ...bounds };
  }

  private number(): number | undefined {
    let digits = "";
    while (/^\d$/.test(this.peek() ?? "")) {
      digits += this.take();
    }
    return digits === "" ? undefined : Number(digits);
  }

  private counted(): { min: number; max?: number } {
    this.take();
    const min = this.number();
    const hasComma = this.peek() === ",";
    this.at += hasComma ? 1 : 0;
    const max = hasComma ? this.number() : min;
    const isMinWithin = min !== undefined && min <= MAX_REPEAT;
    const isMaxWithin = max === undefined || (max >= (min ?? 0) && max <= MAX_REPEAT);
    if (!isMinWithin || !isMaxWithin || this.take() !== "}") {
      throw new Refused();
    }
    return max === undefined ? { min: min ?? 0 } : { min: min ?? 0, max };
  }
}

/** The pattern's tree, or `undefined` when it is longer than the bound or outside the subset. */
export function parsePattern(source: string): PatternNode | undefined {
  if (source.length > MAX_PATTERN_CHARS) {
    return undefined;
  }
  try {
    return new PatternReader(source).whole();
  } catch (error: unknown) {
    if (error instanceof Refused) {
      return undefined;
    }
    throw error;
  }
}
