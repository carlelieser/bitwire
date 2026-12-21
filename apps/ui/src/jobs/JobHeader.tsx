import { type Accessor, For } from "solid-js";

import { nextSort } from "./commands";
import type { JobTable, Sort, SortKey } from "./table";

const COLUMNS: { key: SortKey; label: string; isEnd?: boolean }[] = [
  { key: "name", label: "Name" },
  { key: "size", label: "Size", isEnd: true },
  { key: "progress", label: "Progress" },
  { key: "speed", label: "Speed", isEnd: true },
  { key: "eta", label: "ETA", isEnd: true },
  { key: "state", label: "State" },
  { key: "added", label: "Added" },
];

export function JobHeader(props: { table: JobTable; revision: Accessor<number>; onSort: (sort: Sort | null) => void }) {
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
