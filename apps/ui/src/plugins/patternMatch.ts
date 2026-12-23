// Runs a pattern tree as a Thompson automaton: every state is stepped once
// per character, so a match takes time linear in the text whatever the
// pattern. Like a regular expression's `test`, it finds a match anywhere
// unless `^` and `$` pin it.

import { type CharClass, parsePattern, type PatternNode } from "./pattern";
import { measurePattern } from "./patternSize";

/** The largest size a pattern may have (PLUGINS §7.5): one unit per step the compiler takes. */
export const MAX_PATTERN_SIZE = 4_000;

type State =
  | { kind: "char"; chars: CharClass; next: number }
  | { kind: "split"; next: number; other: number }
  | { kind: "start" | "end"; next: number }
  | { kind: "match" };

class TooLarge extends Error {}

/** Builds states back to front: each fragment is given the state it leads to and returns its entry. */
class Compiler {
  readonly states: State[] = [{ kind: "match" }];
  steps = 0;

  constructor(private readonly limit: number) {}

  private step(): void {
    this.steps += 1;
    if (this.steps > this.limit) {
      throw new TooLarge();
    }
  }

  private add(state: State): number {
    this.step();
    this.states.push(state);
    return this.states.length - 1;
  }

  /** A split whose first branch is filled in later, for loops. */
  private loop(build: (back: number) => number, out: number): number {
    const split = this.add({ kind: "split", next: -1, other: out });
    const body = build(split);
    this.states[split] = { kind: "split", next: body, other: out };
    return split;
  }

  compile(node: PatternNode, next: number): number {
    switch (node.kind) {
      case "class":
        return this.add({ kind: "char", chars: node.chars, next });
      case "start":
      case "end":
        return this.add({ kind: node.kind, next });
      case "concat":
        this.step();
        return node.items.reduceRight((after, item) => this.compile(item, after), next);
      case "alt":
        return node.items.slice(1).reduce((entry, item) => this.add({ kind: "split", next: entry, other: this.compile(item, next) }), this.compile(node.items[0] as PatternNode, next));
      case "repeat":
        this.step();
        return this.repeat(node, next);
    }
  }

  private repeat(node: Extract<PatternNode, { kind: "repeat" }>, next: number): number {
    let entry = node.max === undefined ? this.loop((back) => this.compile(node.item, back), next) : next;
    for (let index = node.min; index < (node.max ?? node.min); index++) {
      entry = this.add({ kind: "split", next: this.compile(node.item, entry), other: next });
    }
    for (let index = 0; index < node.min; index++) {
      entry = this.compile(node.item, entry);
    }
    return entry;
  }
}

/** A compiled pattern: its states and where it starts. */
export interface Matcher {
  states: readonly State[];
  start: number;
}

/** What compiling took: steps over the tree and the automaton, and the matcher unless it was refused. */
export interface Compiled {
  matcher?: Matcher;
  work: number;
}

/** Compiles the pattern, counting the work it took; its size is measured on the tree before anything is built. */
export function compileCounted(source: string): Compiled {
  const tree = parsePattern(source);
  if (tree === undefined) {
    return { work: 0 };
  }
  const measure = measurePattern(tree, MAX_PATTERN_SIZE);
  if (measure.size > MAX_PATTERN_SIZE) {
    return { work: measure.nodes };
  }
  const compiler = new Compiler(measure.size);
  try {
    const start = compiler.compile(tree, 0);
    return { matcher: { start, states: compiler.states }, work: measure.nodes + compiler.steps };
  } catch (error: unknown) {
    if (error instanceof TooLarge) {
      return { work: measure.nodes + compiler.steps };
    }
    throw error;
  }
}

/** The matcher for a pattern, or `undefined` when it is outside the subset or too large. */
export function compilePattern(source: string): Matcher | undefined {
  return compileCounted(source).matcher;
}

function inClass(chars: CharClass, point: number): boolean {
  const isInside = chars.ranges.some(([low, high]) => point >= low && point <= high);
  return isInside !== chars.isNegated;
}

/** Adds `state` and every state it reaches without reading a character, at position `at` of `length`. */
function follow(matcher: Matcher, from: number, place: { at: number; length: number }, into: Set<number>): void {
  const pending = [from];
  for (let index = pending.pop(); index !== undefined; index = pending.pop()) {
    if (into.has(index)) {
      continue;
    }
    into.add(index);
    const state = matcher.states[index];
    if (state?.kind === "split") {
      pending.push(state.other, state.next);
    } else if (state?.kind === "start" && place.at === 0) {
      pending.push(state.next);
    } else if (state?.kind === "end" && place.at === place.length) {
      pending.push(state.next);
    }
  }
}

/** Whether the text matches anywhere. */
export function matches(matcher: Matcher, text: string): boolean {
  const points = [...text].map((char) => char.codePointAt(0) ?? 0);
  let current = new Set<number>();
  for (let at = 0; at <= points.length; at++) {
    const place = { at, length: points.length };
    follow(matcher, matcher.start, place, current);
    if (current.has(0)) {
      return true;
    }
    const point = points[at];
    const next = new Set<number>();
    for (const index of current) {
      const state = matcher.states[index];
      if (point !== undefined && state?.kind === "char" && inClass(state.chars, point)) {
        follow(matcher, state.next, { at: at + 1, length: points.length }, next);
      }
    }
    current = next;
  }
  return false;
}
