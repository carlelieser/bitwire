import { type Accessor, createMemo, createSignal, type JSX, Show } from "solid-js";

import { DetailPane } from "../detail/DetailPane";
import { createLayout } from "../detail/layout";
import type { EngineApi } from "../engine/rpc.gen";
import { type JobAction, openOnEnter } from "./actions";
import type { SizeBase } from "./format";
import { createClock, type createRefresh } from "./hooks";
import { JobList } from "./JobList";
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
  rowHeight: number;
  onAction: (action: JobAction, ids: string[]) => void;
  /** Above the list. */
  children: JSX.Element;
}

/** The list, with the selected jobs' details beside it; Enter and Esc move between the two. */
export function ListAndDetails(props: ListAndDetailsProps) {
  const { table, refresh } = props;
  const now = createClock();
  const layout = createLayout(localStorage);
  const [selection, setSelection] = createSignal<Selection>(EMPTY);
  const selected = createMemo(() => (refresh.revision(), [...selection().selected].flatMap((id) => table.row(id) ?? [])));
  let grid: HTMLDivElement | undefined;
  let pane: HTMLElement | undefined;
  const enter = () => {
    const ids = openOnEnter(selected());
    return ids.length > 0 ? props.onAction("open", ids) : pane?.focus();
  };
  const sort = (next: Sort | null) => {
    table.setSort(next);
    refresh.now();
  };
  return (
    <div class="jobs-area">
      <div class="jobs-column">
        {props.children}
        <Show when={(refresh.revision(), table.size) > 0}>
          <JobList
            table={table}
            rowHeight={props.rowHeight}
            revision={refresh.revision}
            now={now}
            selection={selection}
            sizeBase={props.sizeBase}
            isMac={props.isMac}
            onAction={props.onAction}
            onSort={sort}
            reveal={props.reveal}
            onSelect={setSelection}
            onEnter={enter}
            attach={(element) => (grid = element)}
          />
        </Show>
      </div>
      <Show when={selected().length > 0}>
        <DetailPane
          api={props.api}
          rows={selected()}
          queueNames={props.queueNames}
          layout={layout}
          sizeBase={props.sizeBase}
          onAction={props.onAction}
          onLeave={() => grid?.focus()}
          attach={(element) => (pane = element)}
        />
      </Show>
    </div>
  );
}
