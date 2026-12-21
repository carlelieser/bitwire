// The job list for the selected sidebar view: title, the list or its empty
// state, and job commands.

import { onCleanup, Show } from "solid-js";

import { AddDialog } from "../add/AddDialog";
import { createDropTarget } from "../add/drop";
import { DropHint } from "../add/DropHint";
import { receiveAddRequests } from "../add/incoming";
import { routeToAdd } from "../add/quick";
import { createAddSession } from "../add/session";
import { createAddTriggers } from "../add/triggers";
import { Banner } from "../components";
import type { JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import type { SidebarState } from "../sidebar/state";
import { viewName } from "../sidebar/views";
import type { Shell } from "../shell";
import { createJobsData } from "./data";
import { isEmptyKnown } from "./empty";
import { EmptyState } from "./EmptyState";
import { sizeBase } from "./format";
import { EditSheet } from "../edit/EditSheet";
import { actionRunner, createDialogs, whileConnected } from "./hooks";
import { ListAndDetails } from "./ListAndDetails";
import { RedownloadDialog } from "./RedownloadDialog";
import { RemoveDialog } from "./RemoveDialog";
import { createReveal } from "./reveal";
import type { RowMoves } from "./rowDrag";
import { canReorder } from "./rowOrder";
import { sendMove } from "./runners";
import { ViewTitle } from "./ViewTitle";
import "./joblist.css";

export interface JobsViewProps {
  transport: EngineTransport;
  shell: Shell;
  sidebar: SidebarState;
  rowHeight: number;
  /** *Skip the add dialog* is on. */
  skipAddDialog: () => boolean;
  isDimmed: () => boolean;
}

export function JobsView(props: JobsViewProps) {
  const data = createJobsData(props.transport, props.sidebar);
  const { api, table } = data;
  const isMac = /mac/i.test(navigator.platform);
  const base = sizeBase(navigator.platform);
  const adder = createAddSession();
  const route = routeToAdd({ api, session: adder, findJob: (input) => table.withInput(input)?.job, isSkipping: props.skipAddDialog, storage: localStorage });
  createAddTriggers(adder, isMac, route);
  const isDropOver = createDropTarget(route);
  const reveal = createReveal(props.sidebar, table);
  const added = (jobs: JobView[]) => {
    adder.close();
    reveal.showJobs(jobs);
  };
  const onAdd = (queue?: string) => adder.open("", queue);
  receiveAddRequests(props.shell, (text) => (text === "" ? adder.offer(text) : route(text)));
  onCleanup(props.shell.onShowJob(reveal.showId));
  const { removal, redownload, edit, handlers } = createDialogs(api, table);
  const onAction = whileConnected(props.isDimmed, actionRunner(api, props.shell, handlers));
  const reorder: RowMoves = {
    isAllowed: () => (data.refresh.revision(), canReorder({ view: props.sidebar.view(), sort: table.sort, isDimmed: props.isDimmed() })),
    move: (params) => void sendMove(api, params),
  };
  const list = { reorder, api, table, refresh: data.refresh, queueNames: data.queueNames, reveal: reveal.ids, sizeBase: base, isMac, onAction, isDimmed: props.isDimmed, view: props.sidebar.view };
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
      <RemoveDialog removal={removal} sizeBase={base} />
      <RedownloadDialog redownload={redownload} sizeBase={base} />
      <Show when={edit.jobs()}>
        {(jobs) => <EditSheet api={api} jobs={jobs()} queues={data.queueNames()} sizeBase={base} chooseFolder={props.shell.chooseFolder} onClose={edit.close} />}
      </Show>
      <Show when={adder.initial() !== null}>
        <AddDialog api={api} findJob={(input) => table.withInput(input)?.job} initial={adder.initial() ?? ""} queue={adder.queue()} arrival={adder.arrival} sizeBase={base} isMac={isMac} onClose={adder.close} onAdded={added} chooseFolder={props.shell.chooseFolder} />
      </Show>
    </>
  );
}
