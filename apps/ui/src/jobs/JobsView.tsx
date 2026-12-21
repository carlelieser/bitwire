// The job list for the selected sidebar view: title, the list or its empty
// state, and job commands.

import { onCleanup, Show } from "solid-js";

import { AddDialog } from "../add/AddDialog";
import { Banner } from "../components";
import type { JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import type { SidebarState } from "../sidebar/state";
import { viewName } from "../sidebar/views";
import type { Shell } from "../shell";
import { createJobsData } from "./data";
import { EmptyState } from "./EmptyState";
import { sizeBase } from "./format";
import { actionRunner, whileConnected, createAddOpener, createRedownload, createRemoval } from "./hooks";
import { ListAndDetails } from "./ListAndDetails";
import { RedownloadDialog } from "./RedownloadDialog";
import { RemoveDialog } from "./RemoveDialog";
import { createReveal } from "./reveal";
import type { RowMoves } from "./rowDrag";
import { canReorder } from "./rowOrder";
import { moveRunner } from "./runners";
import { ViewTitle } from "./ViewTitle";
import "./joblist.css";

export interface JobsViewProps {
  transport: EngineTransport;
  shell: Shell;
  sidebar: SidebarState;
  rowHeight: number;
  isDimmed: () => boolean;
}

export function JobsView(props: JobsViewProps) {
  const data = createJobsData(props.transport, props.sidebar);
  const { api, table } = data;
  const isMac = /mac/i.test(navigator.platform);
  const base = sizeBase(navigator.platform);
  const adder = createAddOpener(isMac);
  const reveal = createReveal(props.sidebar, table);
  const added = (jobs: JobView[]) => {
    adder.close();
    reveal.showJobs(jobs);
  };
  const onAdd = () => adder.open("");
  onCleanup(props.shell.onAddDownload(() => adder.initial() === null && onAdd()));
  onCleanup(props.shell.onShowJob(reveal.showId));
  const removal = createRemoval(api, table);
  const redownload = createRedownload(api, table);
  const onAction = whileConnected(props.isDimmed, actionRunner(api, props.shell, { remove: removal.ask, redownload: redownload.ask }));
  const move = moveRunner(api);
  const reorder: RowMoves = {
    isAllowed: () => (data.refresh.revision(), canReorder({ view: props.sidebar.view(), sort: table.sort, isDimmed: props.isDimmed() })),
    move: (params) => void move(params),
  };
  const list = { reorder, api, table, refresh: data.refresh, queueNames: data.queueNames, reveal: reveal.ids, sizeBase: base, isMac, onAction, isDimmed: props.isDimmed, view: props.sidebar.view };
  return (
    <>
      <ListAndDetails {...list} rowHeight={props.rowHeight}>
        <ViewTitle name={viewName(props.sidebar.view(), data.queueNames())} count={data.viewCount()} onAdd={onAdd} />
        <Show when={data.failure()}>{(message) => <Banner severity="danger">{message()}</Banner>}</Show>
        <Show when={data.counts() !== null && (data.refresh.revision(), table.size) === 0}>
          <EmptyState view={props.sidebar.view()} hasPaused={(data.counts()?.states.paused ?? 0) > 0} onAdd={onAdd} onResumeAll={() => onAction("resume", data.pausedIds())} />
        </Show>
      </ListAndDetails>
      <RemoveDialog removal={removal} sizeBase={base} />
      <RedownloadDialog redownload={redownload} sizeBase={base} />
      <Show when={adder.initial() !== null}>
        <AddDialog api={api} findJob={(input) => table.withInput(input)?.job} initial={adder.initial() ?? ""} sizeBase={base} isMac={isMac} onClose={adder.close} onAdded={added} chooseFolder={props.shell.chooseFolder} />
      </Show>
    </>
  );
}
