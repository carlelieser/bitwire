// The Log tab: what happened to the job, oldest first (FEATURES §5 "Detail
// pane", Log).

import { createEffect, createMemo, on, Show } from "solid-js";

import { InlineAlert } from "../components";
import { reasonOf } from "../engine/errors";
import type { EngineApi } from "../engine/rpc.gen";
import type { SizeBase } from "../jobs/format";
import type { Row } from "../jobs/table";
import { createClock } from "../jobs/hooks";
import { copier } from "./copy";
import { createVisibility } from "./live";
import { filterLevels, logText } from "./logModel";
import { createLevels } from "./logLevels";
import { createAnnouncer } from "./logAnnouncer";
import { createLog } from "./logLive";
import { LogList } from "./LogList";
import { LogToolbar } from "./LogToolbar";
import "./log.css";

export interface LogTabProps {
  api: EngineApi;
  row: Row;
  sizeBase: SizeBase;
  /** The engine answers; a log that could not be read is read again when it returns. */
  isConnected: boolean;
}

const LOADING = "Loading the log.";

const copyText = copier();

export function LogTab(props: LogTabProps) {
  const live = createLog(props.api, () => props.row.job, { isVisible: createVisibility(), isConnected: () => props.isConnected });
  const { shown, toggle } = createLevels();
  const now = createClock();
  const wording = () => ({ sizeBase: props.sizeBase, now: now() });
  const entries = createMemo(() => filterLevels(live.log().entries, shown()));
  const announcer = createAnnouncer(live.added, shown, wording);
  const jobId = createMemo(() => props.row.job.id);
  createEffect(on(jobId, announcer.clear, { defer: true }));
  const isLoading = () => !live.isLoaded() && live.failure() === undefined;
  const emptyText = () => {
    const log = live.log();
    if (isLoading()) {
      return LOADING;
    }
    if (!live.isLoaded() || entries().length > 0 || (log.entries.length === 0 && log.hasEarlier)) {
      return undefined;
    }
    return log.entries.length === 0 ? "No events yet." : "No entries at the levels shown.";
  };
  return (
    <div class="log-tab">
      <LogToolbar shown={shown()} onToggle={toggle} isCopyDisabled={entries().length === 0} onCopy={() => void copyText(logText(entries(), live.log().hasEarlier, wording()), "log")} />
      <Show when={live.failure()}>{(failure) => <InlineAlert severity="danger">Bitwire couldn't load the log: {reasonOf(failure())}</InlineAlert>}</Show>
      <LogList
        jobId={jobId()}
        entries={entries()}
        hasEarlier={live.log().hasEarlier}
        wording={wording()}
        emptyText={emptyText()}
        announcement={announcer.text()}
        isBusy={isLoading()}
      />
    </div>
  );
}
