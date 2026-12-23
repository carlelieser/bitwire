// Which rows of a long list are drawn: those in its viewport and a few beyond
// each edge, so 10,000 rows scroll like 10 (FEATURES §5 "Job list", "Add
// dialog"). Rows have one height (the job list) or each their own, measured
// once drawn (the add dialog, whose rows grow a line for a duplicate or a name).

import { type Accessor, batch, createMemo, createSignal, onCleanup, onMount } from "solid-js";

/** Rows drawn beyond each edge so fast scrolling shows no gaps. */
export const OVERSCAN = 8;

/** Where the rows sit, top to bottom. */
export interface RowLayout {
  count: Accessor<number>;
  /** The top of row `index`; `top(count())` is the height of them all. */
  top: (index: number) => number;
  /** The row that holds `offset`. */
  indexAt: (offset: number) => number;
  /** How many rows start above `offset`. */
  endAt: (offset: number) => number;
}

export function fixedRows(count: Accessor<number>, height: Accessor<number>): RowLayout {
  return {
    count,
    top: (index) => index * height(),
    indexAt: (offset) => Math.floor(offset / height()),
    endAt: (offset) => Math.ceil(offset / height()),
  };
}

export interface MeasuredRows extends RowLayout {
  /** Notes the drawn height of the row with `key`. */
  measure: (key: string, height: number) => void;
}

/** The first index whose top is at least `offset` (`isAfter` false), or above it (`isAfter` true). */
function search(tops: Float64Array, offset: number, isAfter: boolean): number {
  let low = 0;
  let high = tops.length - 1;
  while (low < high) {
    const middle = Math.floor((low + high) / 2);
    const isBefore = isAfter ? (tops[middle] ?? 0) <= offset : (tops[middle] ?? 0) < offset;
    [low, high] = isBefore ? [middle + 1, high] : [low, middle];
  }
  return low;
}

/** Rows of their own heights, each `estimate` until it has been drawn. */
export function measuredRows(keys: Accessor<readonly string[]>, estimate: number): MeasuredRows {
  const heights = new Map<string, number>();
  const [version, setVersion] = createSignal(0);
  const tops = createMemo(() => {
    version();
    const all = keys();
    const found = new Float64Array(all.length + 1);
    all.forEach((key, index) => (found[index + 1] = (found[index] ?? 0) + (heights.get(key) ?? estimate)));
    return found;
  });
  const count = () => keys().length;
  return {
    count,
    top: (index) => tops()[Math.max(0, Math.min(index, count()))] ?? 0,
    indexAt: (offset) => Math.max(0, search(tops(), offset, true) - 1),
    endAt: (offset) => Math.min(count(), search(tops(), offset, false)),
    measure: (key, height) => {
      if (heights.get(key) !== height) {
        heights.set(key, height);
        setVersion((value) => value + 1);
      }
    },
  };
}

/** The first row drawn and the one after the last. */
export interface Range {
  first: number;
  last: number;
}

export interface WindowOptions {
  /** The viewport's height until it has been measured, such as its CSS max height. */
  height?: number;
  onWidth?: (width: number) => void;
}

/** Scroll position, viewport height, and the rows they put in view. */
export function createListWindow(layout: RowLayout, options: WindowOptions = {}) {
  const [scrollTop, setScrollTop] = createSignal(0);
  const [height, setHeight] = createSignal(options.height ?? 0);
  let viewport: HTMLElement | undefined;
  onMount(() => {
    if (globalThis.ResizeObserver === undefined || viewport === undefined) {
      return;
    }
    const observer = new ResizeObserver(() => batch(() => {
      setHeight(viewport?.clientHeight ?? 0);
      options.onWidth?.(viewport?.clientWidth ?? 0);
    }));
    observer.observe(viewport);
    onCleanup(() => observer.disconnect());
  });
  const range = createMemo((): Range => ({
    first: Math.max(0, layout.indexAt(scrollTop()) - OVERSCAN),
    last: Math.min(layout.count(), layout.endAt(scrollTop() + height()) + OVERSCAN),
  }), undefined, { equals: (before, after) => before.first === after.first && before.last === after.last });
  /** The rows in view, the last one included, with none beyond the edges. */
  const inView = createMemo((): Range => {
    const first = layout.indexAt(scrollTop());
    return { first, last: Math.max(first, layout.endAt(scrollTop() + height()) - 1) };
  }, undefined, { equals: (before, after) => before.first === after.first && before.last === after.last });
  const scrollTo = (top: number) => {
    setScrollTop(top);
    if (viewport !== undefined) {
      viewport.scrollTop = top;
    }
  };
  /** Scrolls the least distance that brings row `index` into view, from where the viewport is now: a scroll whose event has not come yet counts. */
  const reveal = (index: number) => {
    if (index < 0 || index >= layout.count()) {
      return;
    }
    const now = viewport === undefined ? { top: scrollTop(), height: height() } : { top: viewport.scrollTop, height: viewport.clientHeight };
    const bottom = layout.top(index + 1) - now.height;
    scrollTo(Math.min(Math.max(now.top, bottom), layout.top(index)));
  };
  /** How many rows a page holds, at least one. */
  const pageRows = () => Math.max(1, layout.endAt(scrollTop() + height()) - layout.indexAt(scrollTop()) - 1);
  const attach = (element: HTMLElement) => (viewport = element);
  const onScroll = () => setScrollTop(viewport?.scrollTop ?? 0);
  return { range, inView, reveal, pageRows, scrollTo, toTop: () => scrollTo(0), attach, onScroll };
}

export type ListWindow = ReturnType<typeof createListWindow>;
