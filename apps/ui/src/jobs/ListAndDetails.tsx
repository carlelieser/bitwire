import { type Accessor, createMemo, createSignal, type JSX, Show } from "solid-js";

import { DetailPane } from "../detail/DetailPane";
import { type ColumnState, createColumnState } from "./columnState";
import { createLayout } from "../detail/layout";
import type { EngineApi } from "../engine/rpc.gen";
import type { MenuAnchor } from "../components";
import { type JobAction, menuGroups, openOnEnter } from "./actions";
import type { SizeBase } from "./format";
import { createClock, type createRefresh } from "./hooks";
import { JobList } from "./JobList";
import { JobMenu } from "./JobMenu";
import { EMPTY, type Selection } from "./selection";
import type { JobTable, Sort } from "./table";

interface ListAndDetailsProps {
  api: EngineApi;
  table: JobTable;
  refresh: ReturnType<typeof createRefresh>;
  queueNames: Accessor<ReadonlyMap<string, string>>;
  reveal: Accessor<readonly string[]>;
  sizeBase: SizeBase;
  isMac: boolean;
  isDimmed: () => boolean;
  rowHeight: number;
  onAction: (action: JobAction, ids: string[]) => void;
  /** Above the list. */
  children: JSX.Element;
}

/** What the list and the pane share: the selection, the menu, and where Enter goes. */
function createListState(props: ListAndDetailsProps) {
  const [selection, setSelection] = createSignal<Selection>(EMPTY);
  const [menu, setMenu] = createSignal<MenuAnchor | null>(null);
  const selected = createMemo(() => (props.refresh.revision(), [...selection().selected].flatMap((id) => props.table.row(id) ?? [])));
  const elements: { grid?: HTMLDivElement; pane?: HTMLElement } = {};
  const enter = () => {
    const ids = openOnEnter(selected());
    return ids.length > 0 ? props.onAction("open", ids) : elements.pane?.focus();
  };
  const hasMenu = () => menuGroups(selected(), props.isDimmed()).length > 0;
  const openMenu = (anchor: MenuAnchor) => hasMenu() && setMenu(anchor);
  return { selection, setSelection, menu, setMenu, openMenu, hasMenu, selected, elements, enter };
}

type ListState = ReturnType<typeof createListState>;

/** The list, with the selected jobs' details beside it; Enter and Esc move between the two. */
export function ListAndDetails(props: ListAndDetailsProps) {
  const state = createListState(props);
  const layout = createLayout(localStorage);
  const columns = createColumnState(localStorage, "all");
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
          onMenu={state.openMenu}
          hasMenu={state.hasMenu()}
          isDimmed={props.isDimmed()}
          onLeave={() => state.elements.grid?.focus()}
          attach={(element) => (state.elements.pane = element)}
        />
      </Show>
      <JobMenu rows={state.selected()} isDimmed={props.isDimmed()} anchor={state.menu()} onAction={props.onAction} onClose={() => state.setMenu(null)} />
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
          onAction={list.onAction}
          onSort={sort}
          reveal={list.reveal}
          onSelect={state.setSelection}
          onEnter={state.enter}
          onMenu={state.openMenu}
          attach={(element) => (state.elements.grid = element)}
        />
      </Show>
    </div>
  );
}
