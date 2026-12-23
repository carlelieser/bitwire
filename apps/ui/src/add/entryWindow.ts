// Which of the add dialog's rows are drawn, and how the keyboard moves among
// them (FEATURES §5 "Add dialog", "Keyboard"): the rows in view and a few
// beyond, the row that holds focus wherever it is, one row reached by Tab,
// and the arrow keys, Home, End, and the page keys moving between rows.

import { type Accessor, batch, createMemo, createSelector, createSignal, onCleanup, untrack } from "solid-js";

import { createListWindow, measuredRows } from "../components/listWindow";
import type { RowReader } from "./rows";

/** A row's height until it is drawn: one line of 36 px and the 1 px rule above it. */
export const ROW_ESTIMATE = 37;
/** The list's height until it is measured: its CSS max height. */
const LIST_HEIGHT = 240;

type Step = (index: number, count: number, page: number) => number;

const STEPS: Readonly<Record<string, Step>> = {
  ArrowDown: (index, count) => Math.min(count - 1, index + 1),
  ArrowUp: (index) => Math.max(0, index - 1),
  Home: () => 0,
  End: (_, count) => count - 1,
  PageDown: (index, count, page) => Math.min(count - 1, index + page),
  PageUp: (index, _, page) => Math.max(0, index - page),
};

/** Where `key` moves from row `index` of `count`, a page being `page` rows; none for a key the list leaves alone. */
export function rowStep(key: string, index: number, count: number, page: number): number | undefined {
  const step = STEPS[key];
  return step === undefined || count === 0 ? undefined : step(index, count, page);
}

/** Notes each drawn row's height as it changes, so rows below it sit where they are drawn. */
function createMeasure(measure: (input: string, height: number) => void) {
  const inputs = new WeakMap<Element, string>();
  const observer =
    globalThis.ResizeObserver === undefined
      ? undefined
      : new ResizeObserver((changes) => batch(() => changes.forEach(({ target }) => measure(inputs.get(target) ?? "", (target as HTMLElement).offsetHeight))));
  onCleanup(() => observer?.disconnect());
  return (element: HTMLElement, input: string) => {
    inputs.set(element, input);
    observer?.observe(element);
    onCleanup(() => observer?.unobserve(element));
  };
}

export interface EntryWindowDeps {
  rows: RowReader;
  /** The row selected, which Tab reaches. */
  selected: Accessor<string | undefined>;
  select: (input: string) => void;
}

export function createEntryWindow(deps: EntryWindowDeps) {
  const layout = measuredRows(deps.rows.order, ROW_ESTIMATE);
  const view = createListWindow(layout, { height: LIST_HEIGHT });
  const shown = createMemo(() => deps.rows.order().slice(view.range().first, view.range().last));
  const [focused, setFocused] = createSignal<string | undefined>(undefined);
  /** The row holding focus once it has scrolled out of view: kept drawn, so focus does not fall out of the list. */
  const pinned = createMemo(() => {
    const input = focused();
    return input === undefined || shown().includes(input) || deps.rows.row(input) === undefined ? undefined : input;
  });
  /** The rows drawn and where each is in the whole list. */
  const drawn = createMemo(() => {
    const { first } = view.range();
    const places = new Map(shown().map((input, offset) => [input, first + offset]));
    const kept = pinned();
    if (kept === undefined) {
      return places;
    }
    // In list order, so the row holding focus is never moved among the others, which would take focus from it.
    return new Map([...places.set(kept, untrack(deps.rows.order).indexOf(kept))].sort(([, before], [, after]) => before - after));
  });
  const isSelected = createSelector(deps.selected);
  const isTabStop = createSelector(() => {
    const current = deps.selected() ?? deps.rows.order()[0];
    return current !== undefined && (shown().includes(current) || current === pinned()) ? current : shown()[0];
  });
  const elements = new Map<string, HTMLElement>();
  const track = createMeasure(layout.measure);
  const attach = (element: HTMLElement, input: string) => {
    elements.set(input, element);
    track(element, input);
    onCleanup(() => elements.get(input) === element && elements.delete(input));
  };
  const inputOf = (target: EventTarget | null) => [...elements].find(([, element]) => target instanceof Node && element.contains(target))?.[0];
  /** Moves to the row the key names: selects it, scrolls it into view, and focuses its checkbox. */
  const onKeyDown = (event: KeyboardEvent) => {
    const input = event.target instanceof HTMLInputElement && event.target.type === "checkbox" ? inputOf(event.target) : undefined;
    const order = untrack(deps.rows.order);
    const index = input === undefined ? -1 : order.indexOf(input);
    const next = index < 0 ? undefined : rowStep(event.key, index, order.length, untrack(view.pageRows));
    const target = next === undefined ? undefined : order[next];
    if (target === undefined) {
      return;
    }
    event.preventDefault();
    deps.select(target);
    view.reveal(next as number);
    elements.get(target)?.querySelector<HTMLInputElement>("input[type=checkbox]")?.focus();
  };
  const onFocusIn = (event: FocusEvent) => setFocused(inputOf(event.target));
  const onFocusOut = (event: FocusEvent) => inputOf(event.relatedTarget) === undefined && setFocused(undefined);
  return { layout, view, drawn, isSelected, isTabStop, attach, onKeyDown, onFocusIn, onFocusOut };
}

export type EntryWindow = ReturnType<typeof createEntryWindow>;
