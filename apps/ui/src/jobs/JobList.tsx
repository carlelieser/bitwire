// The virtualized job list (FEATURES §5 "Job list", DESIGN §4.2): only rows
// in view exist in the DOM, so 10,000 jobs scroll like 10.

import { type Accessor, createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show } from "solid-js";

import type { SizeBase } from "./format";
import type { MenuAnchor } from "../components";
import type { JobAction } from "./actions";
import { pointAnchor } from "./anchors";
import type { ColumnState } from "./columnState";
import { JobHeader } from "./JobHeader";
import { JobRow } from "./JobRow";
import { createKeyHandler, type HeldAction } from "./listKeys";
import { createRowDrag, type RowDrag, type RowMoves } from "./rowDrag";
import { createRowSignals, type RowSource } from "./rowSignals";
import { click, contextTarget, prune, type Selection } from "./selection";
import type { WithRows } from "./selectedRows";
import type { Row, Sort } from "./table";

/** Rows drawn beyond each edge so fast scrolling shows no gaps. */
const OVERSCAN = 8;

/** The list as the window read it. */
export interface ListRows extends RowSource {
  ids: Accessor<readonly string[]>;
  /** How many rows the list has, read or not: its jobs and the marked rows of selected jobs it no longer matches. */
  extent: () => number;
  /** Whether the whole order is read. */
  isComplete: () => boolean;
  sort: () => Sort | null;
  /** The rows from `first` to `last` are in view. */
  show: (first: number, last: number) => void;
  /** Reads the order through this index. */
  reach: (index: number) => void;
  /** Whether the window read the job into the list or holds its row, so it can be selected. */
  knows: (id: string) => boolean;
  /** Where the list wants the view's top row to be, after rows above it came or went or the list was read again. */
  anchorIndex: Accessor<number | null>;
  clearAnchor: () => void;
}

export interface JobListProps {
  list: ListRows;
  /** Runs what a key does on the selected jobs' rows, read from the engine where the list holds none. */
  withRows: WithRows;
  /** Changes whenever the table does, at most 4 times a second. */
  revision: Accessor<number>;
  /** Unix seconds. */
  now: Accessor<number>;
  sizeBase: SizeBase;
  columns: ColumnState;
  /** Pixels; follows the density setting. */
  rowHeight: number;
  isMac: boolean;
  /** The engine is away: rows stay, dimmed. */
  isDimmed: () => boolean;
  /** A search is still reading, so the rows may not be all of its answer. */
  isBusy: () => boolean;
  /** A key waits for ids not read yet, as select-all or End may. */
  onWaiting: (isWaiting: boolean) => void;
  /** An action that waits for a new query to place the selected jobs. */
  held?: HeldAction;
  onAction: (action: JobAction, ids: string[], queue?: string) => void;
  onSort: (sort: Sort | null) => void;
  /** Jobs to select and scroll to once they are all in the table. */
  reveal: Accessor<readonly string[]>;
  selection: Accessor<Selection>;
  onSelect: (selection: Selection) => void;
  /** Enter or double-click: open the selected finished jobs, or go on to the details. */
  onEnter: () => void;
  /** The context menu: right-click, Shift+F10, or the Menu key. */
  onMenu: (anchor: MenuAnchor) => void;
  /** Changes with the view; the list scrolls back to the top. */
  viewKey: Accessor<string>;
  /** The grid, so focus can come back to it. */
  attach: (grid: HTMLDivElement) => void;
  /** Drag and Alt+↑/↓ to reorder, where the view allows it. */
  reorder: RowMoves;
}

/** The viewport's height and width, as it is resized. */
function observeSize(element: () => HTMLDivElement | undefined, setHeight: (height: number) => void, onWidth: (width: number) => void) {
  onMount(() => {
    const viewport = element();
    const observer = new ResizeObserver(() => {
      setHeight(viewport?.clientHeight ?? 0);
      onWidth(viewport?.clientWidth ?? 0);
    });
    if (viewport !== undefined) {
      observer.observe(viewport);
    }
    onCleanup(() => observer.disconnect());
  });
}

/** The rows in view, told to the list as they change, and those drawn: the ids read from `first` on. */
function createRowsInView(list: ListRows, place: { scrollTop: Accessor<number>; height: Accessor<number>; rowHeight: Accessor<number> }) {
  const inView = createMemo(() => {
    const first = Math.floor(place.scrollTop() / place.rowHeight());
    return { first, last: Math.max(first, Math.ceil((place.scrollTop() + place.height()) / place.rowHeight()) - 1) };
  }, undefined, { equals: (left, right) => left.first === right.first && left.last === right.last });
  createEffect(() => list.show(inView().first, inView().last));
  return createMemo(() => {
    const ids = list.ids();
    const first = Math.max(0, inView().first - OVERSCAN);
    const last = Math.min(ids.length, inView().last + 1 + OVERSCAN);
    return { first, ids: ids.slice(first, last) };
  });
}

/** Scroll position, viewport height, and the rows they put in view. */
function createViewport(list: ListRows, rowHeight: Accessor<number>, onWidth: (width: number) => void) {
  const [scrollTop, setScrollTop] = createSignal(0);
  const [height, setHeight] = createSignal(0);
  let viewport: HTMLDivElement | undefined;
  observeSize(() => viewport, setHeight, onWidth);
  const visible = createRowsInView(list, { scrollTop, height, rowHeight });
  const scrollTo = (top: number) => {
    if (viewport !== undefined) {
      viewport.scrollTop = top;
    }
    setScrollTop(top);
  };
  /** Scrolls the least distance that brings row `index` into view. */
  const reveal = (index: number) => {
    if (viewport !== undefined && index >= 0) {
      const top = index * rowHeight();
      scrollTo(Math.min(Math.max(viewport.scrollTop, top + rowHeight() - viewport.clientHeight), top));
    }
  };
  createEffect(() => {
    const anchor = list.anchorIndex();
    if (anchor !== null) {
      scrollTo(anchor * rowHeight());
      list.clearAnchor();
    }
  });
  const extent = () => list.extent();
  const pageRows = () => Math.max(1, Math.floor(height() / rowHeight()) - 1);
  return { visible, extent, reveal, toTop: () => scrollTo(0), attach: (element: HTMLDivElement) => (viewport = element), onScroll: () => setScrollTop(viewport?.scrollTop ?? 0), pageRows };
}

interface Pointer {
  select: (id: string, event: MouseEvent) => void;
  openMenu: (id: string, event: MouseEvent) => void;
  drag: RowDrag;
  /** The box rows are placed in, where a drag measures from. */
  rows: () => HTMLElement | undefined;
}

/** A click selects; a right-click, or Ctrl+click on macOS, selects what the menu is about and opens it. */
function pointerHandlers(props: JobListProps, ids: Accessor<readonly string[]>, place: Pick<Pointer, "drag" | "rows">): Pointer {
  const isMenuClick = (event: MouseEvent) => event.button === 2 || (props.isMac && event.ctrlKey);
  return {
    ...place,
    select: (id, event) => {
      if (!isMenuClick(event)) {
        const modifiers = { toggle: props.isMac ? event.metaKey : event.ctrlKey, range: event.shiftKey };
        props.onSelect(click(props.selection(), id, modifiers, ids()));
      }
    },
    openMenu: (id, event) => {
      event.preventDefault();
      props.onSelect(contextTarget(props.selection(), id));
      props.onMenu(pointAnchor(event));
    },
  };
}

/** Selects the jobs asked to be revealed once they are all in the list; a list that appears with nothing asked leaves the selection alone. */
function selectRevealed(reveal: Accessor<readonly string[]>, ids: Accessor<readonly string[]>, select: (next: Selection) => void) {
  let revealed: readonly string[] = [];
  createEffect(() => {
    const wanted = reveal();
    const shown = ids();
    const isRequested = wanted !== revealed && wanted.length > 0;
    if (isRequested && wanted.every((id) => shown.includes(id))) {
      revealed = wanted;
      const topmost = shown.find((id) => wanted.includes(id)) ?? null;
      select({ selected: new Set(wanted), anchor: topmost, focus: topmost });
    }
  });
}

export function JobList(props: JobListProps) {
  const selection = () => props.selection();
  const ids = props.list.ids;
  const view = createViewport(props.list, () => props.rowHeight, props.columns.setAvailable);
  createEffect(on(props.viewKey, view.toTop, { defer: true }));
  const select = (next: Selection) => {
    props.onSelect(prune(next, (id) => props.list.knows(id)));
    view.reveal(next.focus === null ? -1 : ids().indexOf(next.focus));
  };
  selectRevealed(props.reveal, ids, select);
  const keys = createKeyHandler({ ...props, selection, select, ids, extent: view.extent, isComplete: props.list.isComplete, pageRows: view.pageRows, reach: props.list.reach });
  createEffect(() => props.onWaiting(keys.isWaiting()));
  let rows: HTMLDivElement | undefined;
  const drag = createRowDrag({ ids, selected: () => selection().selected, rowHeight: () => props.rowHeight, onMove: props.reorder.move });
  const pointer = pointerHandlers(props, ids, { drag, rows: () => rows });
  const focus = () => selection().focus;
  return (
    <div ref={props.attach} class="job-grid" role="grid" aria-label="Downloads" aria-rowcount={view.extent() + 1} aria-multiselectable={true} data-dimmed={props.isDimmed() ? "" : undefined} aria-busy={props.isBusy() || keys.isWaiting()} style={{ "--job-columns": props.columns.template() }} aria-activedescendant={focus() === null ? undefined : `job-${focus()}`} aria-keyshortcuts={props.reorder.isAllowed() ? "Alt+ArrowUp Alt+ArrowDown" : undefined} tabIndex={0} on:keydown={keys.onWaitKey} onKeyDown={keys.onKeyDown} onPointerDown={keys.cancel}>
      <JobHeader sort={props.list.sort} columns={props.columns} onSort={props.onSort} />
      <div class="job-viewport" ref={view.attach} onScroll={view.onScroll}>
        <div ref={rows} class="job-rows" style={{ height: `${view.extent() * props.rowHeight}px` }}>
          <Show when={drag.line() !== null}>
            <div class="row-drop-line" style={{ transform: `translateY(${(drag.line() ?? 0) * props.rowHeight - 1}px)` }} />
          </Show>
          <For each={view.visible().ids}>
            {(id, at) => <Slot list={props} pointer={pointer} id={id} index={view.visible().first + at()} isSelected={selection().selected.has(id)} />}
          </For>
        </div>
      </div>
    </div>
  );
}

function startDrag(pointer: Pointer, id: string, event: PointerEvent) {
  const rows = pointer.rows();
  if (rows !== undefined) {
    pointer.drag.begin(event, id, rows);
  }
}

/**
 * One job's row, drawn at its index: keyed by the job, not the position, so
 * what a press began on stays that job's though checks move rows meanwhile.
 */
function Slot(props: { list: JobListProps; pointer: Pointer; id: string; index: number; isSelected: boolean }) {
  const id = props.id;
  const { row, isOutside } = createRowSignals(props.list.list, props.list.revision, () => id);
  return (
    <>
      {row() === undefined ? null : (
        <JobRow
          row={row() as Row}
          columns={props.list.columns.keys()}
          index={props.index}
          height={props.list.rowHeight}
          isSelected={props.isSelected}
          isOutside={isOutside()}
          isDimmed={props.list.isDimmed()}
          now={props.list.now()}
          sizeBase={props.list.sizeBase}
          onPointer={(event) => props.pointer.select(id, event)}
          onDragStart={props.list.reorder.isAllowed() ? (event) => startDrag(props.pointer, id, event) : undefined}
          isDragged={props.pointer.drag.moving().includes(id)}
          onContextMenu={(event) => props.pointer.openMenu(id, event)}
          onAction={(action) => props.list.onAction(action, [id])}
          onActivate={props.list.onEnter}
        />
      )}
    </>
  );
}
