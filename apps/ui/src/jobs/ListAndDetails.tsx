import { type Accessor, createComputed, createEffect, createSignal, type JSX, on, Show } from "solid-js";

import { DetailPane } from "../detail/DetailPane";
import { type ColumnState, createColumnState } from "./columnState";
import { createLayout } from "../detail/layout";
import type { EngineApi, ProxyMode } from "../engine/rpc.gen";
import type { MenuAnchor } from "../components";
import { type JobAction, menuGroups, openOnEnter, queueChoices, sizeLimit } from "./actions";
import { showOverCap } from "./byId";
import type { SizeBase } from "./format";
import { createClock, type createRefresh } from "./hooks";
import { JobList } from "./JobList";
import { JobMenu } from "./JobMenu";
import type { RowMoves } from "./rowDrag";
import { type View, viewKey } from "../sidebar/views";
import { EMPTY, prune } from "./selection";
import type { SelectedJobs } from "./selected";
import type { JobTable, Sort } from "./table";

interface ListAndDetailsProps {
  api: EngineApi;
  table: JobTable;
  refresh: ReturnType<typeof createRefresh>;
  /** The first list has come in, so a job missing from the table is gone and not yet unknown. */
  isLoaded: Accessor<boolean>;
  queueNames: Accessor<ReadonlyMap<string, string>>;
  reveal: Accessor<readonly string[]>;
  sizeBase: SizeBase;
  isMac: boolean;
  isDimmed: () => boolean;
  rowHeight: number;
  view: Accessor<View>;
  onAction: (action: JobAction, ids: string[], queue?: string) => void;
  /** Opens the settings window at `section`. */
  onOpenSettings?: (section: string) => void;
  proxyMode?: Accessor<ProxyMode | undefined> | undefined;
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
    if (ids.length === 0) {
      return elements.pane?.focus();
    }
    return sizeLimit("open", selected().length).isDisabled ? showOverCap() : props.onAction("open", ids);
  };
  /** A new view starts with nothing selected; the spec is silent on carrying a selection across. */
  createComputed(on(() => viewKey(props.view()), () => setSelection(EMPTY), { defer: true }));
  /** Results of a new search replace the list, and selected jobs outside them would stay listed; clearing the search keeps the selection. */
  createComputed(on(props.searchKey, (query) => query !== "" && setSelection(EMPTY), { defer: true }));
  /** Selected jobs that leave the view stay listed until deselected (FEATURES §5 "Sorting and order"). */
  createEffect(() => props.table.keep(selection().selected) && props.refresh.now());
  /** A removed job leaves the selection, so **Undo** brings it back unselected (FEATURES §5.1). */
  createEffect(on([props.refresh.revision, props.isLoaded], () => {
    const pruned = prune(selection(), (id) => props.table.row(id) !== undefined);
    return props.isLoaded() && pruned.selected.size < selection().selected.size && setSelection(pruned);
  }));
  const hasMenu = () => menuGroups(selected(), props.isDimmed(), queueChoices(props.queueNames())).length > 0;
  const openMenu = (anchor: MenuAnchor) => hasMenu() && setMenu(anchor);
  return { selection, setSelection, menu, setMenu, openMenu, hasMenu, selected, elements, enter };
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
          queueNames={props.queueNames}
          layout={layout}
          sizeBase={props.sizeBase}
          onAction={props.onAction}
          onOpenSettings={props.onOpenSettings}
          proxyMode={props.proxyMode}
          onMenu={state.openMenu}
          hasMenu={state.hasMenu()}
          isDimmed={props.isDimmed()}
          onLeave={() => state.elements.grid?.focus()}
          attach={(element) => (state.elements.pane = element)}
        />
      </Show>
      <JobMenu rows={state.selected()} queues={queueChoices(props.queueNames())} isDimmed={props.isDimmed()} anchor={state.menu()} onAction={props.onAction} onClose={() => state.setMenu(null)} />
    </div>
  );
}

function ListColumn(props: { list: ListAndDetailsProps; state: ListState; columns: ColumnState }) {
  const { list, state } = props;
  const now = createClock();
  const sort = (next: Sort | null) => {
    list.table.setSort(next);
    list.refresh.now();
  };
  return (
    <div class="jobs-column">
      {list.children}
      <Show when={(list.refresh.revision(), list.table.size) > 0}>
        <JobList
          table={list.table}
          rowHeight={list.rowHeight}
          revision={list.refresh.revision}
          now={now}
          selection={state.selection}
          sizeBase={list.sizeBase}
          columns={props.columns}
          isMac={list.isMac}
          isDimmed={list.isDimmed}
          isBusy={list.isBusy}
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
