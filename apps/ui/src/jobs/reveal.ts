// Which jobs the list should select and scroll to; All opens first when the
// selected view would hide them.

import { createSignal } from "solid-js";

import type { JobView } from "../engine/rpc.gen";
import type { SidebarState } from "../sidebar/state";
import { ALL, isInView } from "../sidebar/views";
import type { JobTable } from "./table";

export function createReveal(sidebar: SidebarState, table: JobTable) {
  const [ids, setIds] = createSignal<string[]>([]);
  const show = (wanted: string[], jobs: readonly JobView[]) => {
    if (!jobs.every((job) => isInView(sidebar.view(), job))) {
      sidebar.select(ALL);
    }
    setIds(wanted);
  };
  return {
    ids,
    /** Jobs the engine just returned, which the table may not hold yet. */
    showJobs: (jobs: readonly JobView[]) => show(jobs.map((job) => job.id), jobs),
    showId: (id: string) => show([id], known(table, [id])),
    showIds: (ids: string[]) => show(ids, known(table, ids)),
  };
}

function known(table: JobTable, ids: readonly string[]): JobView[] {
  return ids.flatMap((id) => table.row(id)?.job ?? []);
}
