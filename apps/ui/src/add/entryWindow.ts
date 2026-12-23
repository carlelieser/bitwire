// Which of the add dialog's rows are drawn, and how the keyboard moves among
// them (FEATURES §5 "Add dialog", "Keyboard"): the rows in view and a few
// beyond, the row that holds focus wherever it is, one row reached by Tab,
// and the arrow keys, Home, End, and the page keys moving between rows.

import { type Accessor, batch, createEffect, createMemo, createSelector, createSignal, onCleanup, untrack } from "solid-js";

import { createListWindow, type ListWindow, measuredRows } from "../components/listWindow";
import type { RowReader } from "./rows";

/** A row's height until it is drawn: one line of 36 px and the 1 px rule above it. */
export const ROW_ESTIMATE = 37;
/** The list's height until it is measured: its CSS max height. */
const LIST_HEIGHT = 240;

/** Where a key moves from: row `index` of `count`, a page being `page` rows. */
export interface RowSpot {
  index: number;
  count: number;
  page: number;
}

type Step = (from: RowSpot) => number;

const STEPS: Readonly<Record<string, Step>> = {
  ArrowDown: ({ index, count }) => Math.min(count - 1, index + 1),
  ArrowUp: ({ index }) => Math.max(0, index - 1),
  Home: () => 0,
  End: ({ count }) => count - 1,
  PageDown: ({ index, count, page }) => Math.min(count - 1, index + page),
  PageUp: ({ index, page }) => Math.max(0, index - page),
};

/** Where `key` moves from `from`; none for a key the list leaves alone. */
export function rowStep(key: string, from: RowSpot): number | undefined {
  const step = STEPS[key];
  return step === undefined || from.count === 0 ? undefined : step(from);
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
  /** Told the selected row and the rows drawn, whenever they change. */
  onShown?: (inputs: readonly string[]) => void;
}

/** The rows drawn and where each is in the whole list: those in view, and the one holding focus wherever it is. */
function createDrawn(rows: RowReader, view: ListWindow) {
  const shown = createMemo(() => rows.order().slice(view.range().first, view.range().last));
  const [focused, setFocused] = createSignal<string | undefined>(undefined);
  /** The row holding focus once it has scrolled out of view: kept drawn, so focus does not fall out of the list. */
  const pinned = createMemo(() => {
    const input = focused();
    return input === undefined || shown().includes(input) || rows.row(input) === undefined ? undefined : input;
  });
  const drawn = createMemo(() => {
    const { first } = view.range();
    const places = new Map(shown().map((input, offset) => [input, first + offset]));
    const kept = pinned();
    if (kept === undefined) {
      return places;
    }
    // In list order, so the row holding focus is never moved among the others, which would take focus from it.
    return new Map([...places.set(kept, untrack(rows.order).indexOf(kept))].sort(([, before], [, after]) => before - after));
  });
  return { shown, pinned, drawn, setFocused };
}

const isControl = (target: EventTarget | null) => target instanceof HTMLInputElement || target instanceof HTMLButtonElement;

/** The controls of a drawn row that take focus, in the order they are drawn. */
const controlsOf = (row: HTMLElement) => [...row.querySelectorAll<HTMLInputElement | HTMLButtonElement>("input, button")].filter((control) => !control.disabled);

const SIDEWAYS: Readonly<Record<string, -1 | 1>> = { ArrowLeft: -1, ArrowRight: 1 };

/** Left and Right move focus among a row's controls, as between the job list's column titles, without choosing a duplicate's treatment; whether the key was one of them. */
function moveSideways(event: KeyboardEvent, row: HTMLElement | undefined): boolean {
  const step = SIDEWAYS[event.key];
  if (step === undefined || row === undefined) {
    return false;
  }
  event.preventDefault();
  const controls = controlsOf(row);
  controls[controls.indexOf(event.target as HTMLInputElement) + step]?.focus();
  return true;
}

/** The drawn rows' elements by input, each measured as it is drawn. */
function createElements(measure: (input: string, height: number) => void) {
  const elements = new Map<string, HTMLElement>();
  const track = createMeasure(measure);
  const attach = (element: HTMLElement, input: string) => {
    elements.set(input, element);
    track(element, input);
    onCleanup(() => elements.get(input) === element && elements.delete(input));
  };
  /** The drawn row that holds `target`. */
  const inputOf = (target: EventTarget | null) => [...elements].find(([, element]) => target instanceof Node && element.contains(target))?.[0];
  return { attach, inputOf, get: (input: string) => elements.get(input) };
}

/** Tells `onShown` the selected row, then the rows drawn, as they change: a scroll costs the rows it draws. */
function followShown(deps: EntryWindowDeps, drawn: () => ReadonlyMap<string, number>) {
  createEffect(() => {
    const selected = deps.selected();
    const inputs = [...drawn().keys()];
    deps.onShown?.(selected === undefined ? inputs : [selected, ...inputs]);
  });
}

export function createEntryWindow(deps: EntryWindowDeps) {
  const layout = measuredRows(deps.rows.order, ROW_ESTIMATE);
  const view = createListWindow(layout, { height: LIST_HEIGHT });
  const { shown, pinned, drawn, setFocused } = createDrawn(deps.rows, view);
  followShown(deps, drawn);
  const isSelected = createSelector(deps.selected);
  const isTabStop = createSelector(() => {
    const current = deps.selected() ?? deps.rows.order()[0];
    return current !== undefined && (shown().includes(current) || current === pinned()) ? current : shown()[0];
  });
  const elements = createElements(layout.measure);
  /** Selects the row, scrolls it into view, and focuses its checkbox. */
  const moveTo = (input: string) => {
    deps.select(input);
    view.reveal(untrack(deps.rows.order).indexOf(input));
    elements.get(input)?.querySelector<HTMLInputElement>("input[type=checkbox]")?.focus();
  };
  /** Left and Right move among the focused row's controls; the other keys move to the row they name. */
  const onKeyDown = (event: KeyboardEvent) => {
    const input = isControl(event.target) ? elements.inputOf(event.target) : undefined;
    if (input === undefined || moveSideways(event, elements.get(input))) {
      return;
    }
    const order = untrack(deps.rows.order);
    const index = order.indexOf(input);
    const next = index < 0 ? undefined : rowStep(event.key, { index, count: order.length, page: untrack(view.pageRows) });
    const target = next === undefined ? undefined : order[next];
    if (target !== undefined) {
      event.preventDefault();
      moveTo(target);
    }
  };
  const onFocusIn = (event: FocusEvent) => setFocused(elements.inputOf(event.target));
  const onFocusOut = (event: FocusEvent) => elements.inputOf(event.relatedTarget) === undefined && setFocused(undefined);
  return { layout, view, drawn, isSelected, isTabStop, attach: elements.attach, moveTo, onKeyDown, onFocusIn, onFocusOut };
}

export type EntryWindow = ReturnType<typeof createEntryWindow>;
