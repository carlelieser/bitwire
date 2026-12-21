import { type Accessor, createSignal, For } from "solid-js";

import { boxAnchor, pointAnchor } from "./anchors";
import type { MenuAnchor } from "../components";
import type { ColumnState } from "./columnState";
import { ColumnMenu } from "./ColumnMenu";
import { columnLabel, isEndColumn, type ColumnKey, neighbour } from "./columns";
import { trackPointer } from "./columnPointer";
import { createReorder, type Reorder } from "./columnReorder";
import { nextSort } from "./commands";
import type { JobTable, Sort } from "./table";

/** Pixels a column changes by for each Alt+Shift+arrow press. */
const KEY_STEP = 16;

interface HeaderProps {
  table: JobTable;
  revision: Accessor<number>;
  columns: ColumnState;
  onSort: (sort: Sort | null) => void;
}

function focusTitle(header: HTMLElement, key: ColumnKey | undefined) {
  header.querySelector<HTMLElement>(`[data-column="${key}"] button`)?.focus();
}

export function JobHeader(props: HeaderProps) {
  const reorder = createReorder(props.columns);
  const [menu, setMenu] = createSignal<MenuAnchor | null>(null);
  const [tabKey, setTabKey] = createSignal<ColumnKey>("name");
  const direction = (key: ColumnKey) => {
    props.revision();
    const sort = props.table.sort;
    return sort?.key === key ? sort.direction : "none";
  };
  const tabStop = () => (props.columns.keys().includes(tabKey()) ? tabKey() : props.columns.keys()[0]);
  return (
    <div class="job-header" role="row" aria-rowindex={1} onContextMenu={(event) => (event.preventDefault(), setMenu(pointAnchor(event)))}>
      <For each={props.columns.keys()}>
        {(key) => (
          <div
            class={isEndColumn(key) ? "cell end" : "cell"}
            role="columnheader"
            aria-sort={direction(key)}
            data-column={key}
            data-dragging={reorder.dragging() === key ? "" : undefined}
            data-drop={reorder.drop()?.key === key ? reorder.drop()?.side : undefined}
          >
            <ColumnTitle
              column={key}
              columns={props.columns}
              reorder={reorder}
              isTabStop={tabStop() === key}
              onFocus={() => setTabKey(key)}
              onSort={() => props.onSort(nextSort(props.table.sort, key))}
              onMenu={setMenu}
            />
            <ColumnEdge column={key} columns={props.columns} />
          </div>
        )}
      </For>
      <ColumnMenu columns={props.columns} anchor={menu()} onClose={() => setMenu(null)} />
    </div>
  );
}

interface TitleProps {
  column: ColumnKey;
  columns: ColumnState;
  reorder: Reorder;
  isTabStop: boolean;
  onFocus: () => void;
  onSort: () => void;
  onMenu: (anchor: MenuAnchor) => void;
}

/** Click sorts and drag moves; Left and Right go between titles, Alt+arrows move the column, Alt+Shift+arrows resize it. */
function ColumnTitle(props: TitleProps) {
  return (
    <button
      type="button"
      tabIndex={props.isTabStop ? 0 : -1}
      aria-keyshortcuts="Alt+ArrowLeft Alt+ArrowRight Alt+Shift+ArrowLeft Alt+Shift+ArrowRight"
      onFocus={() => props.onFocus()}
      onPointerDown={(event) => event.button === 0 && props.reorder.begin(event, props.column)}
      onClick={() => !props.reorder.wasDragged() && props.onSort()}
      onKeyDown={(event) => titleKey(event, props)}
    >
      {columnLabel(props.column)}
    </button>
  );
}

function titleKey(event: KeyboardEvent, props: TitleProps) {
  if (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey)) {
    event.preventDefault();
    event.stopPropagation();
    props.onMenu(boxAnchor(event.currentTarget as HTMLElement, true));
    return;
  }
  const step = event.key === "ArrowLeft" ? -1 : event.key === "ArrowRight" ? 1 : undefined;
  if (step === undefined) {
    return;
  }
  event.preventDefault();
  const header = (event.currentTarget as HTMLElement).closest<HTMLElement>(".job-header") as HTMLElement;
  const target = neighbour(props.columns.keys(), props.column, step);
  if (!event.altKey) {
    focusTitle(header, target);
  } else if (event.shiftKey) {
    props.columns.resize(props.column, props.columns.widthOf(props.column) + step * KEY_STEP);
  } else if (target !== undefined) {
    props.columns.move(props.column, target);
    focusTitle(header, props.column);
  }
}

/** The grab area on a column's right edge. */
function ColumnEdge(props: { column: ColumnKey; columns: ColumnState }) {
  const onPointerDown = (event: PointerEvent) => {
    event.preventDefault();
    event.stopPropagation();
    const origin = event.clientX;
    const start = props.columns.widthOf(props.column);
    trackPointer(event, {
      onMove: (move) => props.columns.preview(props.column, start + move.clientX - origin),
      onEnd: (end) => props.columns.resize(props.column, start + end.clientX - origin),
      onCancel: props.columns.cancel,
    });
  };
  return <div class="column-edge" aria-hidden="true" onPointerDown={onPointerDown} />;
}
