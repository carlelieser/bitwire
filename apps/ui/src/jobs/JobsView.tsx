// The All view: title, the job list or its empty state, and job commands.

import { Download, Plus } from "lucide-solid";
import { type Accessor, createMemo, createSignal, type JSX, onCleanup, Show } from "solid-js";

import { AddDialog } from "../add/AddDialog";
import { Banner, Button } from "../components";
import { DetailPane } from "../detail/DetailPane";
import { createLayout } from "../detail/layout";
import { createQueueNames } from "../detail/live";
import { EngineApi, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import type { Shell } from "../shell";
import { type SizeBase, sizeBase } from "./format";
import { createAddOpener, createClock, createRefresh } from "./hooks";
import { JobList } from "./JobList";
import { type Command, send } from "./commands";
import { EMPTY, type Selection } from "./selection";
import { JobSync } from "./sync";
import { JobTable, type Sort } from "./table";
import "./joblist.css";

const countFormat = new Intl.NumberFormat();

export function JobsView(props: { transport: EngineTransport; shell: Shell; rowHeight: number }) {
  const api = new EngineApi(props.transport);
  const table = new JobTable();
  const refresh = createRefresh();
  const [failure, setFailure] = createSignal<string | null>(null);
  const sync = new JobSync(api, table, refresh.markDirty);
  onCleanup(() => sync.stop());
  sync.start(props.transport).catch((error: unknown) => setFailure(`Bitwire couldn't load your downloads: ${describe(error)}`));
  const queueNames = createQueueNames(api, props.transport, (error) => setFailure(`Bitwire couldn't load your queues: ${describe(error)}`));
  const count = () => (refresh.revision(), table.size);
  const isMac = /mac/i.test(navigator.platform);
  const base = sizeBase(navigator.platform);
  const adder = createAddOpener(isMac);
  const [reveal, setReveal] = createSignal<string[]>([]);
  const added = (jobs: JobView[]) => {
    adder.close();
    setReveal(jobs.map((job) => job.id));
  };
  const onAdd = () => adder.open("");
  onCleanup(props.shell.onAddDownload(() => adder.initial() === null && onAdd()));
  onCleanup(props.shell.onShowJob((id) => setReveal([id])));
  const list = { api, table, refresh, queueNames, reveal, sizeBase: base, isMac, onCommand: commandRunner(api, setFailure) };
  return (
    <>
      <ListAndDetails {...list} rowHeight={props.rowHeight}>
        <Title count={count()} onAdd={onAdd} />
        <Show when={failure()}>{(message) => <Banner severity="danger">{message()}</Banner>}</Show>
        <Show when={count() === 0}>
          <EmptyState onAdd={onAdd} />
        </Show>
      </ListAndDetails>
      <Show when={adder.initial() !== null}>
        <AddDialog api={api} findJob={(input) => table.withInput(input)?.job} initial={adder.initial() ?? ""} sizeBase={base} isMac={isMac} onClose={adder.close} onAdded={added} chooseFolder={props.shell.chooseFolder} />
      </Show>
    </>
  );
}

interface ListAndDetailsProps {
  api: EngineApi;
  table: JobTable;
  refresh: ReturnType<typeof createRefresh>;
  queueNames: Accessor<ReadonlyMap<string, string>>;
  reveal: Accessor<readonly string[]>;
  sizeBase: SizeBase;
  isMac: boolean;
  rowHeight: number;
  onCommand: (command: Command, ids: string[]) => void;
  /** Above the list. */
  children: JSX.Element;
}

/** The list, with the selected jobs' details beside it; Enter and Esc move between the two. */
function ListAndDetails(props: ListAndDetailsProps) {
  const { table, refresh } = props;
  const now = createClock();
  const layout = createLayout(localStorage);
  const [selection, setSelection] = createSignal<Selection>(EMPTY);
  const selected = createMemo(() => (refresh.revision(), [...selection().selected].flatMap((id) => table.row(id) ?? [])));
  let grid: HTMLDivElement | undefined;
  let pane: HTMLElement | undefined;
  const sort = (next: Sort | null) => {
    table.setSort(next);
    refresh.now();
  };
  return (
    <div class="jobs-area">
      <div class="jobs-column">
        {props.children}
        <Show when={(refresh.revision(), table.size) > 0}>
          <JobList
            table={table}
            rowHeight={props.rowHeight}
            revision={refresh.revision}
            now={now}
            selection={selection}
            sizeBase={props.sizeBase}
            isMac={props.isMac}
            onCommand={props.onCommand}
            onSort={sort}
            reveal={props.reveal}
            onSelect={setSelection}
            onEnter={() => pane?.focus()}
            attach={(element) => (grid = element)}
          />
        </Show>
      </div>
      <Show when={selected().length > 0}>
        <DetailPane
          api={props.api}
          rows={selected()}
          queueNames={props.queueNames}
          layout={layout}
          sizeBase={props.sizeBase}
          onCommand={props.onCommand}
          onLeave={() => grid?.focus()}
          attach={(element) => (pane = element)}
        />
      </Show>
    </div>
  );
}

/** Sends the command; a failure shows in the banner until the next success. */
function commandRunner(api: EngineApi, setFailure: (message: string | null) => void) {
  return (command: Command, ids: string[]) => {
    const what = ids.length === 1 ? "the download" : `${ids.length} downloads`;
    send(api, { command, ids }).then(
      () => setFailure(null),
      (error: unknown) => setFailure(`Bitwire couldn't ${command} ${what}: ${describe(error)}`),
    );
  };
}

function Title(props: { count: number; onAdd: () => void }) {
  return (
    <header class="job-list-title">
      <h1>All</h1>
      <span class="count numeric">· {countFormat.format(props.count)}</span>
      <Button onClick={() => props.onAdd()}>
        <Plus size={16} stroke-width={1.75} aria-hidden={true} />
        Add
      </Button>
    </header>
  );
}

function EmptyState(props: { onAdd: () => void }) {
  return (
    <div class="empty-state">
      <Download size={20} stroke-width={1.75} aria-hidden={true} />
      <p>No downloads yet</p>
      <Button variant="primary" onClick={() => props.onAdd()}>
        Add a download
      </Button>
    </div>
  );
}

function describe(error: unknown): string {
  if (typeof error === "string" && error.length > 0) {
    return error;
  }
  return error instanceof Error ? error.message : "the engine gave no reason.";
}
