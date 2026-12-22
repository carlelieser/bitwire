// The virtualized job list (FEATURES §5 "Job list", DESIGN §4.2): only rows
// in view exist in the DOM, so 10,000 jobs scroll like 10.

import { type Accessor, createEffect, createMemo, createSignal, Index, on, onCleanup, onMount, Show } from "solid-js";

import type { SizeBase } from "./format";
import type { MenuAnchor } from "../components";
import { finishedIds, isAvailable, type JobAction, unfinishedIds } from "./actions";
import { pointAnchor, rowAnchor } from "./anchors";
import { spaceActions } from "./commands";
import type { ColumnState } from "./columnState";
import { JobHeader } from "./JobHeader";
import { JobRow } from "./JobRow";
import { type KeyIntent, keyIntent } from "./keys";
import { createRowDrag, type RowDrag, type RowMoves } from "./rowDrag";
import { reorderKey, stepMove } from "./rowOrder";
import { createRowSignals } from "./rowSignals";
import { click, contextTarget, move, prune, type Selection, selectAll } from "./selection";
import type { JobTable, Row, Sort } from "./table";

/** Rows drawn beyond each edge so fast scrolling shows no gaps. */
const OVERSCAN = 8;

export interface JobListProps {
  table: JobTable;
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

/** Scroll position, viewport height, and the rows they put in view. */
function createWindow(ids: Accessor<readonly string[]>, rowHeight: Accessor<number>, onWidth: (width: number) => void) {
  const [scrollTop, setScrollTop] = createSignal(0);
  const [height, setHeight] = createSignal(0);
  let viewport: HTMLDivElement | undefined;
  onMount(() => {
    const observer = new ResizeObserver(() => {
      setHeight(viewport?.clientHeight ?? 0);
      onWidth(viewport?.clientWidth ?? 0);
    });
    if (viewport !== undefined) {
      observer.observe(viewport);
    }
    onCleanup(() => observer.disconnect());
  });
  const visible = createMemo(() => {
    const all = ids();
    const first = Math.max(0, Math.floor(scrollTop() / rowHeight()) - OVERSCAN);
    const last = Math.min(all.length, Math.ceil((scrollTop() + height()) / rowHeight()) + OVERSCAN);
    return all.slice(first, last).map((id, offset) => ({ id, index: first + offset }));
  });
  /** Scrolls the least distance that brings row `index` into view. */
  const reveal = (index: number) => {
    if (viewport === undefined || index < 0) {
      return;
    }
    const top = index * rowHeight();
    const bottom = top + rowHeight() - viewport.clientHeight;
    viewport.scrollTop = Math.min(Math.max(viewport.scrollTop, bottom), top);
  };
  const toTop = () => {
    if (viewport !== undefined) {
      viewport.scrollTop = 0;
    }
    setScrollTop(0);
  };
  const attach = (element: HTMLDivElement) => (viewport = element);
  const onScroll = () => setScrollTop(viewport?.scrollTop ?? 0);
  return { visible, reveal, toTop, attach, onScroll };
}

interface Keys {
  selection: Accessor<Selection>;
  select: (next: Selection) => void;
  ids: Accessor<readonly string[]>;
}

/** Where the keyboard opens the context menu: at the row it is on. */
function openMenuAtFocus(props: JobListProps, focus: string | null) {
  const anchor = focus === null ? null : rowAnchor(focus);
  if (anchor !== null) {
    props.onMenu(anchor);
  }
}

function run(props: JobListProps, keys: Keys, intent: KeyIntent) {
  const selected = [...keys.selection().selected];
  const rows = selected.flatMap((id) => props.table.row(id) ?? []);
  switch (intent.type) {
    case "move":
      return keys.select(move(keys.selection(), intent.step, intent.extend, keys.ids()));
    case "select-all":
      return keys.select(selectAll(keys.selection(), keys.ids()));
    case "space":
      return props.isDimmed() ? undefined : spaceActions(rows).forEach((action) => props.onAction(action.command, action.ids));
    case "enter":
      return props.onEnter();
    case "reveal":
      return props.onAction("reveal", finishedIds(rows));
    case "copy":
      return props.onAction("copy", selected);
    case "edit":
      return props.onAction("edit", unfinishedIds(rows));
    case "remove":
      return isAvailable("remove", props.isDimmed()) ? props.onAction("remove", selected) : undefined;
    case "menu":
      return openMenuAtFocus(props, keys.selection().focus);
  }
}

/** Alt+↑/↓ reorders, arrows move, ⌘/Ctrl+A selects all, Space pauses or resumes, ⌘/Ctrl+R reveals, Delete removes, Shift+F10 opens the menu. */
function keyHandler(props: JobListProps, keys: Keys) {
  return (event: KeyboardEvent) => {
    const step = props.reorder.isAllowed() ? reorderKey(event) : undefined;
    if (step !== undefined) {
      event.preventDefault();
      const params = stepMove(keys.ids(), keys.selection().selected, step);
      return params === undefined ? undefined : props.reorder.move(params);
    }
    const intent = keyIntent(event, props.isMac);
    if (intent !== undefined) {
      run(props, keys, intent);
      event.preventDefault();
    }
  };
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
  const ids = createMemo(() => (props.revision(), props.table.ids()), undefined, { equals: false });
  const view = createWindow(ids, () => props.rowHeight, props.columns.setAvailable);
  createEffect(on(props.viewKey, view.toTop, { defer: true }));
  const select = (next: Selection) => {
    props.onSelect(prune(next, (id) => props.table.row(id) !== undefined));
    view.reveal(next.focus === null ? -1 : ids().indexOf(next.focus));
  };
  selectRevealed(props.reveal, ids, select);
  const onKeyDown = keyHandler(props, { selection, select, ids });
  let rows: HTMLDivElement | undefined;
  const drag = createRowDrag({ ids, selected: () => selection().selected, rowHeight: () => props.rowHeight, onMove: props.reorder.move });
  const pointer = pointerHandlers(props, ids, { drag, rows: () => rows });
  const focus = () => selection().focus;
  return (
    <div ref={props.attach} class="job-grid" role="grid" aria-label="Downloads" aria-rowcount={ids().length + 1} aria-multiselectable={true} data-dimmed={props.isDimmed() ? "" : undefined} aria-busy={props.isBusy()} style={{ "--job-columns": props.columns.template() }} aria-activedescendant={focus() === null ? undefined : `job-${focus()}`} aria-keyshortcuts={props.reorder.isAllowed() ? "Alt+ArrowUp Alt+ArrowDown" : undefined} tabIndex={0} onKeyDown={onKeyDown}>
      <JobHeader table={props.table} revision={props.revision} columns={props.columns} onSort={props.onSort} />
      <div class="job-viewport" ref={view.attach} onScroll={view.onScroll}>
        <div ref={rows} class="job-rows" style={{ height: `${ids().length * props.rowHeight}px` }}>
          <Show when={drag.line() !== null}>
            <div class="row-drop-line" style={{ transform: `translateY(${(drag.line() ?? 0) * props.rowHeight - 1}px)` }} />
          </Show>
          <Index each={view.visible()}>
            {(item) => (
              <Slot list={props} pointer={pointer} id={item().id} index={item().index} isSelected={selection().selected.has(item().id)} />
            )}
          </Index>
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

/** One visible position; shows whichever job scrolled into it. */
function Slot(props: { list: JobListProps; pointer: Pointer; id: string; index: number; isSelected: boolean }) {
  const { row, isOutside } = createRowSignals(props.list.table, props.list.revision, () => props.id);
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
          onPointer={(event) => props.pointer.select(props.id, event)}
          onDragStart={props.list.reorder.isAllowed() ? (event) => startDrag(props.pointer, props.id, event) : undefined}
          isDragged={props.pointer.drag.moving().includes(props.id)}
          onContextMenu={(event) => props.pointer.openMenu(props.id, event)}
          onAction={(action) => props.list.onAction(action, [props.id])}
          onActivate={props.list.onEnter}
        />
      )}
    </>
  );
}
