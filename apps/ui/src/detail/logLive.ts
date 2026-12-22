// Solid's side of the log: the selected job's entries, read while the tab shows.

import { type Accessor, createEffect, createMemo, createSignal, on, onCleanup } from "solid-js";

import type { EngineApi, JobView, LogEntryView } from "../engine/rpc.gen";
import { viewState } from "../jobs/format";
import { watchLog } from "./logFeed";
import { EMPTY_LOG, type LogState } from "./logModel";

/** Visible rows refresh at 4 Hz (FEATURES §5 "Detail pane"). */
const LOG_MS = 250;

/** What decides whether the log can be read now. */
export interface LogEnvironment {
  /** The window shows. */
  isVisible: Accessor<boolean>;
  /** The engine answers; the log is read again when it returns. */
  isConnected: Accessor<boolean>;
}

interface Watched {
  id: string;
  state: JobView["state"];
  isConnected: boolean;
}

/** Whether only the polling stopped (the window hid), leaving nothing new to read. */
function isOnlyStopping(previous: Watched | undefined, current: Watched, every: number | null): boolean {
  const isSameJobState = previous?.id === current.id && previous.state === current.state;
  return isSameJobState && previous.isConnected === current.isConnected && every === null;
}

/** What the tab shows: the log, once read, and the entries the last read added. */
export function createLog(api: EngineApi, job: Accessor<JobView>, environment: LogEnvironment) {
  const [log, setLog] = createSignal<LogState>();
  const [added, setAdded] = createSignal<readonly LogEntryView[]>([]);
  const [failure, setFailure] = createSignal<unknown>();
  const id = createMemo(() => job().id);
  const state = createMemo(() => job().state);
  const everyMs = createMemo(() => (environment.isVisible() && viewState(state()) === "downloading" ? LOG_MS : null));
  let watched: Watched | undefined;
  const reset = () => {
    setLog(undefined);
    setAdded([]);
    setFailure(undefined);
  };
  const onLog = (next: LogState, entries: readonly LogEntryView[]) => {
    setAdded(entries);
    setLog(next);
  };
  createEffect(
    on([id, state, everyMs, environment.isConnected], ([jobId, jobState, every, isConnected]) => {
      const previous = watched;
      const current = { id: jobId, state: jobState, isConnected };
      watched = current;
      const isSameJob = previous?.id === jobId;
      if (!isSameJob) {
        reset();
      }
      if (!isConnected || isOnlyStopping(previous, current, every)) {
        return;
      }
      const from = isSameJob ? log() : undefined;
      const listener = { onLog, onRead: () => setFailure(undefined), onFailure: setFailure };
      onCleanup(watchLog(api, { id: jobId, everyMs: every, ...(from === undefined ? {} : { from }) }, listener));
    }),
  );
  return { log: () => log() ?? EMPTY_LOG, isLoaded: () => log() !== undefined, added, failure };
}
