// What header clicks and Space do in the job list (FEATURES §5 "Job list").

import type { EngineApi, JobsResult } from "../engine/rpc.gen";
import type { Row, Sort, SortKey } from "./table";

export type Command = "pause" | "resume" | "retry" | "restart";

/** A command and the jobs it acts on. */
export interface Action {
  command: Command;
  ids: string[];
}

/** Each command acts only on jobs in a state the engine accepts it from. */
export function send(api: EngineApi, action: Action): Promise<JobsResult> {
  const { command, ids } = action;
  switch (command) {
    case "pause":
      return api.jobPause({ ids });
    case "resume":
      return api.jobResume({ ids });
    case "retry":
      return api.jobRetry({ ids });
    case "restart":
      return api.jobRetry({ ids, isRestart: true });
  }
}

const PAUSABLE = new Set(["queued", "waiting", "starting", "resolving", "active", "verifying", "post_processing"]);

/** Ascending, then descending, then back to the default order. */
export function nextSort(current: Sort | null, key: SortKey): Sort | null {
  if (current?.key !== key) {
    return { key, direction: "ascending" };
  }
  return current.direction === "ascending" ? { key, direction: "descending" } : null;
}

/** Commands in context-menu order, each with the jobs it applies to. */
export function applicable(rows: readonly Row[]): Action[] {
  const idsIn = (isIn: (row: Row) => boolean) => rows.filter(isIn).map((row) => row.job.id);
  const failed = idsIn((row) => row.job.state === "failed");
  const actions: Action[] = [
    { command: "pause", ids: idsIn((row) => PAUSABLE.has(row.job.state)) },
    { command: "resume", ids: idsIn((row) => row.job.state === "paused") },
    { command: "retry", ids: failed },
    { command: "restart", ids: failed },
  ];
  return actions.filter((action) => action.ids.length > 0);
}

/** Space pauses what can be paused; when nothing can, it resumes and retries. */
export function spaceActions(rows: readonly Row[]): Action[] {
  const actions = applicable(rows);
  const pause = actions.filter((action) => action.command === "pause");
  return pause.length > 0 ? pause : actions.filter((action) => action.command !== "restart");
}
