// Solid's side of the log: the selected job's entries, read while the tab shows.

import { type Accessor, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import type { EngineApi, JobView, LogEntryView } from "../engine/rpc.gen";
import { viewState } from "../jobs/format";
import { createVisibility } from "./live";
import { watchLog } from "./logFeed";
import { EMPTY_LOG, type LogState } from "./logModel";

/** Visible rows refresh at 4 Hz (FEATURES §5 "Detail pane"). */
const LOG_MS = 250;

/** What the tab shows: the log, once read, and the entries the last read added. */
export function createLog(api: EngineApi, job: Accessor<JobView>) {
  const [log, setLog] = createSignal<LogState>();
  const [added, setAdded] = createSignal<readonly LogEntryView[]>([]);
  const [failure, setFailure] = createSignal<unknown>();
  const isVisible = createVisibility();
  const id = createMemo(() => job().id);
  const state = createMemo(() => job().state);
  const everyMs = createMemo(() => (isVisible() && viewState(state()) === "downloading" ? LOG_MS : null));
  let watchedId: string | undefined;
  createEffect(
    on([id, state, everyMs], ([jobId, , every]) => {
      const isSameJob = jobId === watchedId;
      watchedId = jobId;
      if (!isSameJob) {
        setLog(undefined);
        setAdded([]);
        setFailure(undefined);
      }
      const onLog = (next: LogState, entries: readonly LogEntryView[]) => {
        setAdded(entries);
        setLog(next);
      };
      const from = isSameJob ? log() : undefined;
      const listener = { onLog, onRead: () => setFailure(undefined), onFailure: setFailure };
      onCleanup(watchLog(api, { id: jobId, everyMs: every, ...(from === undefined ? {} : { from }) }, listener));
    }),
  );
  return { log: () => log() ?? EMPTY_LOG, isLoaded: () => log() !== undefined, added, failure };
}
