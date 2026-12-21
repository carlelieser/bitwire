// The All view: title, the job list or its empty state, and job commands.

import { Download, Plus } from "lucide-solid";
import { createSignal, onCleanup, Show } from "solid-js";

import { AddDialog } from "../add/AddDialog";
import { Banner, Button } from "../components";
import { createQueueNames } from "../detail/live";
import { EngineApi, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import type { Shell } from "../shell";
import { sizeBase } from "./format";
import { actionRunner, whileConnected, createAddOpener, createRedownload, createRefresh, createRemoval } from "./hooks";
import { ListAndDetails } from "./ListAndDetails";
import { RedownloadDialog } from "./RedownloadDialog";
import { RemoveDialog } from "./RemoveDialog";
import { describe } from "./failure";
import { JobSync } from "./sync";
import { JobTable } from "./table";
import "./joblist.css";

const countFormat = new Intl.NumberFormat();

export function JobsView(props: { transport: EngineTransport; shell: Shell; rowHeight: number; isDimmed: () => boolean }) {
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
  const removal = createRemoval(api, table);
  const redownload = createRedownload(api, table);
  const list = { api, table, refresh, queueNames, reveal, sizeBase: base, isMac, onAction: whileConnected(props.isDimmed, actionRunner(api, props.shell, { remove: removal.ask, redownload: redownload.ask })), isDimmed: props.isDimmed };
  return (
    <>
      <ListAndDetails {...list} rowHeight={props.rowHeight}>
        <Title count={count()} onAdd={onAdd} />
        <Show when={failure()}>{(message) => <Banner severity="danger">{message()}</Banner>}</Show>
        <Show when={count() === 0}>
          <EmptyState onAdd={onAdd} />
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
