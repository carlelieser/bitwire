import { type Accessor, createComputed, createEffect, createSignal, type JSX, on, Show } from "solid-js";

import { DetailPane } from "../detail/DetailPane";
import { type ColumnState, createColumnState } from "./columnState";
import { createLayout } from "../detail/layout";
import type { EngineApi } from "../engine/rpc.gen";
import type { MenuAnchor } from "../components";
import { type JobAction, menuGroups, openOnEnter, queueChoices } from "./actions";
import type { SizeBase } from "./format";
import { createClock, type createRefresh } from "./hooks";
import { JobList, type ListRows } from "./JobList";
import { JobMenu } from "./JobMenu";
import type { RowMoves } from "./rowDrag";
import { type View, viewKey } from "../sidebar/views";
import { EMPTY, prune } from "./selection";
import type { SelectedJobs } from "./selected";
import type { WithRows } from "./selectedRows";
import type { JobListView } from "./listLive";
import type { JobTable, Row, Sort } from "./table";

interface ListAndDetailsProps {
  api: EngineApi;
  /** Every job, for the details of a selected job whose row the list's window let go. */
  table: JobTable;
  /** Runs an action on the rows of the jobs named, read from the engine where the list holds none. */
  withRows: WithRows;
  list: JobListView;
  refresh: ReturnType<typeof createRefresh>;
  queueNames: Accessor<ReadonlyMap<string, string>>;
  reveal: Accessor<readonly string[]>;
  sizeBase: SizeBase;
  isMac: boolean;
  isDimmed: () => boolean;
  rowHeight: number;
  view: Accessor<View>;
  onAction: (action: JobAction, ids: string[], queue?: string) => void;
  reorder: RowMoves;
  chosen: SelectedJobs;
  /** The query whose results the list shows, empty for the whole list; a new one starts with nothing selected and the list at its top. */
  searchKey: Accessor<string>;
  /** The answer to the query is on its way. */
  isBusy: Accessor<boolean>;
  /** Hands over the grid, so focus can go to it from outside. */
  attachGrid: (grid: HTMLDivElement) => void;
  /** Above the list. */
  children: JSX.Element;
}

/** What the list and the pane share: the selection, the menu, and where Enter goes. */
function createListState(props: ListAndDetailsProps) {
  const { selection, setSelection, selected } = props.chosen;
  const [menu, setMenu] = createSignal<MenuAnchor | null>(null);
  const elements: { grid?: HTMLDivElement; pane?: HTMLElement } = {};
  const enter = () => {
    const ids = openOnEnter(selected());
    return ids.length > 0 ? props.onAction("open", ids) : elements.pane?.focus();
  };
  /** A new view starts with nothing selected; the spec is silent on carrying a selection across. */
  createComputed(on(() => viewKey(props.view()), () => setSelection(EMPTY), { defer: true }));
  /** Results of a new search replace the list, and selected jobs outside them would stay listed; clearing the search keeps the selection. */
  createComputed(on(props.searchKey, (query) => query !== "" && setSelection(EMPTY), { defer: true }));
  /** Selected jobs that leave the view stay listed until deselected (FEATURES §5 "Sorting and order"). */
  createEffect(() => props.list.window.pin(selection().selected));
  /** A job the engine removed leaves the selection, so **Undo** brings it back unselected (FEATURES §5.1). */
  createEffect(on(props.refresh.revision, () => {
    const gone = props.list.window.rows.takeGone();
    const pruned = gone.size === 0 ? selection() : prune(selection(), (id) => !gone.has(id));
    return pruned.selected.size < selection().selected.size && setSelection(pruned);
  }));
  const hasMenu = () => menuGroups(selected(), props.isDimmed(), queueChoices(props.queueNames())).length > 0;
  /** Every selected job's row, for an action on the selection, read from the engine where the list holds none. */
  const withSelected = (run: (rows: readonly Row[]) => void) => props.withRows([...selection().selected], run);
  const openMenu = (anchor: MenuAnchor) => hasMenu() && setMenu(anchor);
  return { selection, setSelection, menu, setMenu, openMenu, hasMenu, selected, withSelected, elements, enter };
}

type ListState = ReturnType<typeof createListState>;

/** The list, with the selected jobs' details beside it; Enter and Esc move between the two. */
export function ListAndDetails(props: ListAndDetailsProps) {
  const state = createListState(props);
  const layout = createLayout(localStorage);
  const columns = createColumnState(localStorage, () => viewKey(props.view()));
  return (
    <div class="jobs-area">
      <ListColumn list={props} state={state} columns={columns} />
      <Show when={state.selected().length > 0}>
        <DetailPane
          api={props.api}
          rows={state.selected()}
          count={state.selection().selected.size}
          withSelected={state.withSelected}
          queueNames={props.queueNames}
          layout={layout}
          sizeBase={props.sizeBase}
          onAction={props.onAction}
          onMenu={state.openMenu}
          hasMenu={state.hasMenu()}
          isDimmed={props.isDimmed()}
          onLeave={() => state.elements.grid?.focus()}
          attach={(element) => (state.elements.pane = element)}
        />
      </Show>
      <JobMenu rows={state.selected()} withSelected={state.withSelected} queues={queueChoices(props.queueNames())} isDimmed={props.isDimmed()} anchor={state.menu()} onAction={props.onAction} onClose={() => state.setMenu(null)} />
    </div>
  );
}

/** What the grid draws from: the window's order, rows, and marks. */
function windowRows(list: JobListView): ListRows {
  const window = list.window;
  return {
    ids: list.ids,
    extent: list.extent,
    isComplete: list.isComplete,
    sort: list.sort,
    show: list.show,
    reach: (index) => window.reach(index),
    row: (id) => window.row(id),
    knows: (id) => window.rows.knows(id),
    isOutside: (id) => window.rows.isOutside(id),
    anchorIndex: list.anchorIndex,
    clearAnchor: list.clearAnchor,
  };
}

function ListColumn(props: { list: ListAndDetailsProps; state: ListState; columns: ColumnState }) {
  const { list, state } = props;
  const now = createClock();
  const sort = (next: Sort | null) => list.list.setSort(next);
  const rows = windowRows(list.list);
  return (
    <div class="jobs-column">
      {list.children}
      <Show when={list.list.ids().length > 0}>
        <JobList
          list={rows}
          withRows={list.withRows}
          rowHeight={list.rowHeight}
          revision={list.refresh.revision}
          now={now}
          selection={state.selection}
          sizeBase={list.sizeBase}
          columns={props.columns}
          isMac={list.isMac}
          isDimmed={list.isDimmed}
          isBusy={list.isBusy}
          onWaiting={list.list.setWaiting}
          held={list.list.held}
          onAction={list.onAction}
          onSort={sort}
          viewKey={() => `${viewKey(list.view())}\n${list.searchKey()}`}
          reveal={list.reveal}
          onSelect={state.setSelection}
          onEnter={state.enter}
          onMenu={state.openMenu}
          attach={(element) => ((state.elements.grid = element), list.attachGrid(element))}
          reorder={list.reorder}
        />
      </Show>
    </div>
  );
}
