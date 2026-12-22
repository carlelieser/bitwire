// The job list for the selected sidebar view: title, the list or its empty
// state, and job commands.

import { onCleanup, Show } from "solid-js";

import { createDesktopAlerts } from "../alerts/desktopAlerts";
import { DropHint } from "../add/DropHint";
import { createAddFlow } from "../add/flow";
import { notAppliedNotice } from "../add/notApplied";
import { Banner, toasts } from "../components";
import type { JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import type { SpeedLimit } from "../limits/speedLimit";
import type { SidebarState } from "../sidebar/state";
import { viewName } from "../sidebar/views";
import type { Shell } from "../shell";
import { createPaletteContext } from "../palette/context";
import { PaletteHost } from "../palette/PaletteHost";
import type { ClientSettingsStore } from "../settings/client";
import { createJobsData } from "./data";
import { isEmptyKnown } from "./empty";
import { EmptyState } from "./EmptyState";
import { sizeBase } from "./format";
import { actionRunner, createDialogs, whileConnected } from "./hooks";
import { ListAndDetails } from "./ListAndDetails";
import { JobSheets } from "./JobSheets";
import { createReveal } from "./reveal";
import { createSelected } from "./selected";
import type { RowMoves } from "./rowDrag";
import { canReorder } from "./rowOrder";
import { sendMove } from "./runners";
import { ViewTitle } from "./ViewTitle";
import "./joblist.css";
import "./listtitle.css";

export interface JobsViewProps {
  transport: EngineTransport;
  shell: Shell;
  sidebar: SidebarState;
  rowHeight: number;
  /** *Skip the add dialog* is on. */
  skipAddDialog: () => boolean;
  client: ClientSettingsStore;
  limit: SpeedLimit;
  onRestartEngine: () => void;
  isDimmed: () => boolean;
}

export function JobsView(props: JobsViewProps) {
  const data = createJobsData(props.transport, props.sidebar);
  const { api, table } = data;
  const isMac = /mac/i.test(navigator.platform);
  const base = sizeBase(navigator.platform);
  const findJob = (input: string) => table.withInput(input)?.job;
  const { session: adder, route, isDropOver } = createAddFlow({ api, shell: props.shell, findJob, isMac, isSkipping: props.skipAddDialog });
  const reveal = createReveal(props.sidebar, table);
  const added = (jobs: JobView[], notApplied: string[]) => {
    adder.close();
    reveal.showJobs(jobs);
    const notice = notAppliedNotice(notApplied);
    if (notice !== undefined) {
      toasts.show({ message: notice });
    }
  };
  const onAdd = (queue?: string) => adder.open("", queue);
  onCleanup(props.shell.onShowJob(reveal.showId));
  onCleanup(props.shell.onShowJobs(reveal.showIds));
  createDesktopAlerts({ shell: props.shell, add: (text) => void route(text) });
  const dialogs = createDialogs(api, table);
  const onAction = whileConnected(props.isDimmed, actionRunner(api, props.shell, dialogs.handlers));
  const reorder: RowMoves = {
    isAllowed: () => (data.refresh.revision(), canReorder({ view: props.sidebar.view(), sort: table.sort, isDimmed: props.isDimmed() })),
    move: (params) => void sendMove(api, params),
  };
  const chosen = createSelected(table, data.refresh);
  const window = { jobAction: onAction, showJob: reveal.showId, showView: props.sidebar.select, add: (text: string) => adder.open(text), restartEngine: props.onRestartEngine };
  const palette = createPaletteContext({ api, shell: props.shell, client: props.client, limit: props.limit, window, data, chosen, isDimmed: props.isDimmed, isMac });
  const list = { chosen, reorder, api, table, refresh: data.refresh, queueNames: data.queueNames, reveal: reveal.ids, sizeBase: base, isMac, onAction, isDimmed: props.isDimmed, view: props.sidebar.view };
  return (
    <>
      <ListAndDetails {...list} rowHeight={props.rowHeight}>
        <ViewTitle name={viewName(props.sidebar.view(), data.queueNames())} count={data.viewCount()} onAdd={onAdd} />
        <Show when={data.failure()}>{(message) => <Banner severity="danger">{message()}</Banner>}</Show>
        <Show when={data.counts() !== null && isEmptyKnown(props.sidebar.view(), data.hasHadJobs()) && (data.refresh.revision(), table.size) === 0}>
          <EmptyState view={props.sidebar.view()} hasPaused={(data.counts()?.states.paused ?? 0) > 0} hasHadJobs={data.hasHadJobs() === true} isMac={isMac} onAdd={onAdd} onResumeAll={() => onAction("resume", data.pausedIds())} />
        </Show>
      </ListAndDetails>
      <DropHint isOver={isDropOver} />
      <PaletteHost context={palette} />
      <JobSheets api={api} shell={props.shell} dialogs={dialogs} adder={adder} queueNames={data.queueNames} findJob={findJob} onAdded={added} sizeBase={base} isMac={isMac} />
    </>
  );
}
