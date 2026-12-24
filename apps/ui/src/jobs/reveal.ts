// Which jobs the list should select and scroll to; All opens first when the
// selected view would hide them.

import { createSignal } from "solid-js";

import { toasts, type ToastQueue } from "../components/toasts";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { SidebarState } from "../sidebar/state";
import { ALL, isInView } from "../sidebar/views";
import { readAllById, readFailedText } from "./byId";

export function createReveal(sidebar: SidebarState, api: Pick<EngineApi, "jobList">, queue: ToastQueue = toasts) {
  const [ids, setIds] = createSignal<string[]>([]);
  /** Counts the shows, so the answer to an older one is dropped. */
  let turn = 0;
  const show = (jobs: readonly JobView[]) => {
    if (!jobs.every((job) => isInView(sidebar.view(), job))) {
      sidebar.select(ALL);
    }
    setIds(jobs.map((job) => job.id));
  };
  /** Reads the jobs the shell or a plugin named; one that is gone is left out. */
  const showNamed = async (named: string[]) => {
    const mine = ++turn;
    try {
      const jobs = await readAllById(api, named);
      if (mine === turn) {
        show(jobs);
      }
    } catch (error) {
      if (mine === turn) {
        queue.show({ message: readFailedText("show", named.length, error) });
      }
    }
  };
  return {
    ids,
    /** Jobs the engine just returned, which need no read. */
    showJobs: (jobs: readonly JobView[]) => (turn += 1, show(jobs)),
    showId: (id: string) => showNamed([id]),
    showIds: showNamed,
  };
}
