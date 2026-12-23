// A pattern's size (PLUGINS §7.5): what building its automaton costs, read
// from the tree before anything is built. Every unit is one step the
// compiler takes, so a repeat of an item that adds no states, as in
// `(){1000}`, still costs its count, and nested repeats multiply.

import type { PatternNode } from "./pattern";

/** The size, and how many tree nodes were read to find it. */
export interface PatternMeasure {
  size: number;
  nodes: number;
}

type Repeat = Extract<PatternNode, { kind: "repeat" }>;

/** `1 + n·s + (m − n)·(s + 1)`, or `1 + n·s + s + 1` without a most. */
function repeatSize(node: Repeat, item: number): number {
  const loop = node.max === undefined ? item + 1 : 0;
  const optional = (node.max ?? node.min) - node.min;
  return 1 + node.min * item + optional * (item + 1) + loop;
}

/** Sizes past `limit` are held at `limit + 1`, so a deep nest of repeats stays a finite number. */
export function measurePattern(node: PatternNode, limit: number): PatternMeasure {
  let nodes = 0;
  const sizeOf = (current: PatternNode): number => {
    nodes += 1;
    switch (current.kind) {
      case "class":
      case "start":
      case "end":
        return 1;
      case "concat":
        return Math.min(limit + 1, current.items.reduce((sum, item) => sum + sizeOf(item), 1));
      case "alt":
        return Math.min(limit + 1, current.items.reduce((sum, item) => sum + sizeOf(item), current.items.length - 1));
      case "repeat":
        return Math.min(limit + 1, repeatSize(current, sizeOf(current.item)));
    }
  };
  return { size: sizeOf(node), nodes };
}
