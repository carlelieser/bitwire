// The virtualized job list (FEATURES §5 "Job list", DESIGN §4.2): only rows
// in view exist in the DOM, so 10,000 jobs scroll like 10.

import { type Accessor, createEffect, createMemo, createSignal, For, Index, onCleanup, onMount } from "solid-js";

import type { SizeBase } from "./format";
import { finishedIds, type JobAction } from "./actions";
import { nextSort, spaceActions } from "./commands";
import { JobRow } from "./JobRow";
import { keyIntent } from "./keys";
import { click, move, prune, type Selection, selectAll } from "./selection";
import type { JobTable, Row, Sort, SortKey } from "./table";

/** Rows drawn beyond each edge so fast scrolling shows no gaps. */
const OVERSCAN = 8;

const COLUMNS: { key: SortKey; label: string; isEnd?: boolean }[] = [
  { key: "name", label: "Name" },
  { key: "size", label: "Size", isEnd: true },
  { key: "progress", label: "Progress" },
  { key: "speed", label: "Speed", isEnd: true },
  { key: "eta", label: "ETA", isEnd: true },
  { key: "state", label: "State" },
  { key: "added", label: "Added" },
];

export interface JobListProps {
  table: JobTable;
  /** Changes whenever the table does, at most 4 times a second. */
  revision: Accessor<number>;
  /** Unix seconds. */
  now: Accessor<number>;
  sizeBase: SizeBase;
  /** Pixels; follows the density setting. */
  rowHeight: number;
  isMac: boolean;
  onAction: (action: JobAction, ids: string[]) => void;
  onSort: (sort: Sort | null) => void;
  /** Jobs to select and scroll to once they are all in the table. */
  reveal: Accessor<readonly string[]>;
  selection: Accessor<Selection>;
  onSelect: (selection: Selection) => void;
  /** Enter or double-click: open the selected finished jobs, or go on to the details. */
  onEnter: () => void;
  /** The grid, so focus can come back to it. */
  attach: (grid: HTMLDivElement) => void;
}

/** Scroll position, viewport height, and the rows they put in view. */
function createWindow(ids: Accessor<readonly string[]>, rowHeight: Accessor<number>) {
  const [scrollTop, setScrollTop] = createSignal(0);
  const [height, setHeight] = createSignal(0);
  let viewport: HTMLDivElement | undefined;
  onMount(() => {
    const observer = new ResizeObserver(() => setHeight(viewport?.clientHeight ?? 0));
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
  const attach = (element: HTMLDivElement) => (viewport = element);
  const onScroll = () => setScrollTop(viewport?.scrollTop ?? 0);
  return { visible, reveal, attach, onScroll };
}

interface Keys {
  selection: Accessor<Selection>;
  select: (next: Selection) => void;
  ids: Accessor<readonly string[]>;
}

/** Arrows move, ⌘/Ctrl+A selects all, Space pauses or resumes, ⌘/Ctrl+R reveals, Delete removes. */
function keyHandler(props: JobListProps, keys: Keys) {
  const selectedRows = () => [...keys.selection().selected].flatMap((id) => props.table.row(id) ?? []);
  return (event: KeyboardEvent) => {
    const intent = keyIntent(event, props.isMac);
    if (intent === undefined) {
      return;
    }
    switch (intent.type) {
      case "move":
        keys.select(move(keys.selection(), intent.step, intent.extend, keys.ids()));
        break;
      case "select-all":
        keys.select(selectAll(keys.selection(), keys.ids()));
        break;
      case "space":
        spaceActions(selectedRows()).forEach((action) => props.onAction(action.command, action.ids));
        break;
      case "enter":
        props.onEnter();
        break;
      case "reveal":
        props.onAction("reveal", finishedIds(selectedRows()));
        break;
      case "remove":
        props.onAction("remove", [...keys.selection().selected]);
        break;
    }
    event.preventDefault();
  };
}

export function JobList(props: JobListProps) {
  const selection = () => props.selection();
  const ids = createMemo(() => (props.revision(), props.table.ids()), undefined, { equals: false });
  const view = createWindow(ids, () => props.rowHeight);
  const select = (next: Selection) => {
    props.onSelect(prune(next, (id) => props.table.row(id) !== undefined));
    view.reveal(next.focus === null ? -1 : ids().indexOf(next.focus));
  };
  let revealed: readonly string[] = [];
  createEffect(() => {
    const wanted = props.reveal();
    const shown = ids();
    if (wanted !== revealed && wanted.every((id) => shown.includes(id))) {
      revealed = wanted;
      const topmost = shown.find((id) => wanted.includes(id)) ?? null;
      select({ selected: new Set(wanted), anchor: topmost, focus: topmost });
    }
  });
  const onKeyDown = keyHandler(props, { selection, select, ids });
  const onPointer = (id: string, event: MouseEvent) => {
    const modifiers = { toggle: props.isMac ? event.metaKey : event.ctrlKey, range: event.shiftKey };
    props.onSelect(click(selection(), id, modifiers, ids()));
  };
  const focus = () => selection().focus;
  return (
    <div ref={props.attach} class="job-grid" role="grid" aria-label="Downloads" aria-rowcount={ids().length + 1} aria-multiselectable={true} aria-activedescendant={focus() === null ? undefined : `job-${focus()}`} tabIndex={0} onKeyDown={onKeyDown}>
      <Header table={props.table} revision={props.revision} onSort={props.onSort} />
      <div class="job-viewport" ref={view.attach} onScroll={view.onScroll}>
        <div class="job-rows" style={{ height: `${ids().length * props.rowHeight}px` }}>
          <Index each={view.visible()}>
            {(item) => (
              <Slot list={props} id={item().id} index={item().index} isSelected={selection().selected.has(item().id)} onPointer={(event) => onPointer(item().id, event)} />
            )}
          </Index>
        </div>
      </div>
    </div>
  );
}

function Header(props: { table: JobTable; revision: Accessor<number>; onSort: (sort: Sort | null) => void }) {
  const direction = (key: SortKey) => {
    props.revision();
    const sort = props.table.sort;
    return sort?.key === key ? sort.direction : "none";
  };
  return (
    <div class="job-header" role="row" aria-rowindex={1}>
      <For each={COLUMNS}>
        {(column) => (
          <div class={column.isEnd ? "cell end" : "cell"} role="columnheader" aria-sort={direction(column.key)}>
            <button type="button" tabIndex={-1} onClick={() => props.onSort(nextSort(props.table.sort, column.key))}>
              {column.label}
            </button>
          </div>
        )}
      </For>
    </div>
  );
}

/** One visible position; shows whichever job scrolled into it. */
function Slot(props: { list: JobListProps; id: string; index: number; isSelected: boolean; onPointer: (event: MouseEvent) => void }) {
  const row = () => (props.list.revision(), props.list.table.row(props.id));
  return (
    <>
      {row() === undefined ? null : (
        <JobRow
          row={row() as Row}
          index={props.index}
          height={props.list.rowHeight}
          isSelected={props.isSelected}
          now={props.list.now()}
          sizeBase={props.list.sizeBase}
          onPointer={props.onPointer}
          onAction={(action) => props.list.onAction(action, [props.id])}
          onActivate={props.list.onEnter}
        />
      )}
    </>
  );
}
