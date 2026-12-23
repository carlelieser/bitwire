// Runs a pattern tree as a Thompson automaton (PLUGINS §7.5). The tree's
// size is measured before anything is built, and building takes exactly that
// many steps. A match visits each state at most once per position, so it
// takes at most size × (length + 1) steps whatever the pattern.

import { type CharClass, parsePattern, type PatternNode } from "./pattern";
import { measurePattern } from "./patternSize";

export const PATTERN_BOUNDS = {
  /** The largest size a pattern may have. */
  size: 4_000,
  /** The most steps one match may take: size × (longest text + 1). */
  steps: 1_048_576,
  /** The longest text a pattern is matched against when its field sets no `maxLength`. */
  textLength: 4_096,
  /** The most steps all the matches of one `list` or `map` field take together: no more than one text's. */
  fieldSteps: 1_048_576,
  /** The most characters a `list` field's entries, or a `map` field's keys and values, hold together. */
  fieldChars: 16_384,
} as const;

const CHAR = 0;
const SPLIT = 1;
const START = 2;
const END = 3;
const MATCH = 4;

/** A compiled pattern: one entry per state in each array, state 0 the match. */
export interface Matcher {
  readonly kinds: Uint8Array;
  readonly next: Int32Array;
  readonly other: Int32Array;
  readonly classes: readonly (CharClass | undefined)[];
  readonly start: number;
  /** Every state reached from `start` without reading, away from both ends of the text. */
  readonly startClosure: Int32Array;
  readonly size: number;
  /** A longer text never matches. */
  readonly maxLength: number;
}

class TooLarge extends Error {}

/** The position a closure is taken at when it must hold at every position but the ends. */
const AWAY_FROM_ENDS = -3;

/** Builds states back to front: each fragment is given the state it leads to and returns its entry. */
class Compiler {
  readonly kinds: number[] = [MATCH];
  readonly next: number[] = [-1];
  readonly other: number[] = [-1];
  readonly classes: (CharClass | undefined)[] = [undefined];
  steps = 0;

  constructor(private readonly limit: number) {}

  private step(): void {
    this.steps += 1;
    if (this.steps > this.limit) {
      throw new TooLarge();
    }
  }

  private add(kind: number, next: number, other = -1): number {
    this.step();
    this.kinds.push(kind);
    this.next.push(next);
    this.other.push(other);
    this.classes.push(undefined);
    return this.kinds.length - 1;
  }

  compile(node: PatternNode, next: number): number {
    switch (node.kind) {
      case "class": {
        const state = this.add(CHAR, next);
        this.classes[state] = node.chars;
        return state;
      }
      case "start":
        return this.add(START, next);
      case "end":
        return this.add(END, next);
      case "concat":
        this.step();
        return node.items.reduceRight((after, item) => this.compile(item, after), next);
      case "alt":
        return node.items.slice(1).reduce((entry, item) => this.add(SPLIT, entry, this.compile(item, next)), this.compile(node.items[0] as PatternNode, next));
      case "repeat":
        this.step();
        return this.repeat(node, next);
    }
  }

  private repeat(node: Extract<PatternNode, { kind: "repeat" }>, next: number): number {
    let entry = next;
    if (node.max === undefined) {
      entry = this.add(SPLIT, -1, next);
      this.next[entry] = this.compile(node.item, entry);
    }
    for (let index = node.min; index < (node.max ?? node.min); index++) {
      entry = this.add(SPLIT, this.compile(node.item, entry), next);
    }
    for (let index = 0; index < node.min; index++) {
      entry = this.compile(node.item, entry);
    }
    return entry;
  }
}

/** What compiling took: steps over the tree and the automaton, and the matcher unless it was refused. */
export interface Compiled {
  matcher?: Matcher;
  work: number;
}

/** Whether `size` × (`maxLength` + 1) keeps one match within the step bound. */
const fitsSteps = (size: number, maxLength: number) => size * (maxLength + 1) <= PATTERN_BOUNDS.steps;

function build(tree: PatternNode, size: number, maxLength: number): { matcher: Matcher; steps: number } {
  const compiler = new Compiler(size);
  const start = compiler.compile(tree, 0);
  const states = { kinds: Uint8Array.from(compiler.kinds), next: Int32Array.from(compiler.next), other: Int32Array.from(compiler.other) };
  const draft = { ...states, classes: compiler.classes, start, size, maxLength };
  return { matcher: { ...draft, startClosure: new Walk(draft, -1).closure(start) }, steps: compiler.steps };
}

/** Compiles the pattern for texts up to `maxLength`, counting the work it took. */
export function compileCounted(source: string, maxLength: number = PATTERN_BOUNDS.textLength): Compiled {
  const tree = parsePattern(source);
  if (tree === undefined) {
    return { work: 0 };
  }
  const measure = measurePattern(tree, PATTERN_BOUNDS.size);
  if (measure.size > PATTERN_BOUNDS.size || !fitsSteps(measure.size, maxLength)) {
    return { work: measure.nodes };
  }
  try {
    const built = build(tree, measure.size, maxLength);
    return { matcher: built.matcher, work: measure.nodes + built.steps };
  } catch (error: unknown) {
    if (error instanceof TooLarge) {
      return { work: measure.nodes + measure.size };
    }
    throw error;
  }
}

/** The matcher for a pattern, or `undefined` when it is outside the language, too large, or too slow for texts of `maxLength`. */
export function compilePattern(source: string, maxLength?: number): Matcher | undefined {
  return compileCounted(source, maxLength).matcher;
}

function inClass(chars: CharClass | undefined, point: number): boolean {
  const isInside = chars !== undefined && chars.ranges.some(([low, high]) => point >= low && point <= high);
  return chars !== undefined && isInside !== chars.isNegated;
}

/** The char states active at one position, and whether the match state was reached there. */
class Active {
  readonly states: Int32Array;
  count = 0;
  isMatch = false;

  constructor(size: number) {
    this.states = new Int32Array(size);
  }
}

/** One match over a text of `length` code points (-1 while compiling): `seen` holds the last position each state was reached at. */
class Walk {
  steps = 0;
  private readonly seen: Int32Array;
  private readonly stack: Int32Array;

  constructor(
    private readonly matcher: Omit<Matcher, "startClosure">,
    private readonly length: number,
  ) {
    this.seen = new Int32Array(matcher.kinds.length).fill(-2);
    this.stack = new Int32Array(matcher.kinds.length);
  }

  private push(state: number, at: number, top: number): number {
    if (this.seen[state] === at) {
      return top;
    }
    this.seen[state] = at;
    this.stack[top] = state;
    return top + 1;
  }

  /** Adds `from` and every state it reaches at `at` without reading into `into`. */
  follow(from: number, at: number, into: Active): void {
    const { kinds, next, other } = this.matcher;
    let top = this.push(from, at, 0);
    while (top > 0) {
      top -= 1;
      const state = this.stack[top] ?? 0;
      this.steps += 1;
      const kind = kinds[state];
      const isPassable = kind === SPLIT || (kind === START && at === 0) || (kind === END && at === this.length);
      if (kind === CHAR) {
        into.states[into.count++] = state;
      }
      into.isMatch ||= kind === MATCH;
      top = isPassable ? this.push(next[state] ?? 0, at, top) : top;
      top = kind === SPLIT ? this.push(other[state] ?? 0, at, top) : top;
    }
  }

  /** Every state `from` reaches away from both ends, for `Matcher.startClosure`. */
  closure(from: number): Int32Array {
    this.follow(from, AWAY_FROM_ENDS, new Active(this.matcher.kinds.length));
    const states: number[] = [];
    this.seen.forEach((mark, state) => {
      if (mark === AWAY_FROM_ENDS) {
        states.push(state);
      }
    });
    return Int32Array.from(states);
  }

  /** The start's states at `at`: read from the closure away from the ends, followed at them. */
  enter(matcher: Matcher, at: number, into: Active): void {
    if (at === 0 || at === this.length) {
      this.follow(matcher.start, at, into);
      return;
    }
    for (const state of matcher.startClosure) {
      this.steps += 1;
      if (this.seen[state] === at) {
        continue;
      }
      this.seen[state] = at;
      const kind = matcher.kinds[state];
      if (kind === CHAR) {
        into.states[into.count++] = state;
      }
      into.isMatch ||= kind === MATCH;
    }
  }
}

/** Whether the text matches, and the steps it took; `isOverBudget` when it stopped at its budget, without an answer. */
export interface PatternRun {
  isMatch: boolean;
  steps: number;
  isOverBudget: boolean;
}

/**
 * Matches anywhere in the text unless `^` and `$` pin it. At each position
 * the start's states are entered first, then the previous position's
 * transitions are followed, so no state is counted twice at one position.
 */
export function runPattern(matcher: Matcher, text: string, budget: number = PATTERN_BOUNDS.steps): PatternRun {
  const points = [...text].map((char) => char.codePointAt(0) ?? 0);
  if (points.length > matcher.maxLength) {
    return { isMatch: false, steps: 0, isOverBudget: false };
  }
  const walk = new Walk(matcher, points.length);
  let previous = new Active(0);
  for (let at = 0; at <= points.length; at++) {
    const current = new Active(matcher.kinds.length);
    walk.enter(matcher, at, current);
    for (let index = 0; index < previous.count; index++) {
      const state = previous.states[index] ?? 0;
      if (inClass(matcher.classes[state], points[at - 1] ?? -1)) {
        walk.follow(matcher.next[state] ?? 0, at, current);
      }
    }
    if (current.isMatch) {
      return { isMatch: true, steps: walk.steps, isOverBudget: false };
    }
    if (walk.steps > budget) {
      return { isMatch: false, steps: walk.steps, isOverBudget: true };
    }
    previous = current;
  }
  return { isMatch: false, steps: walk.steps, isOverBudget: false };
}

/** Whether the text matches anywhere. */
export function matches(matcher: Matcher, text: string): boolean {
  return runPattern(matcher, text).isMatch;
}
