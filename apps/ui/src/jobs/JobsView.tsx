// The All view: title, the job list or its empty state, and job commands.

import { Download, Plus } from "lucide-solid";
import { createSignal, onCleanup, Show } from "solid-js";

import { AddDialog } from "../add/AddDialog";
import { Banner, Button } from "../components";
import { EngineApi, type JobView } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import { sizeBase } from "./format";
import { JobList } from "./JobList";
import type { Command } from "./commands";
import { JobSync } from "./sync";
import { JobTable, type Sort } from "./table";
import "./joblist.css";

/** Visible rows refresh at 4 Hz (FEATURES §5 "Live updates"). */
const REFRESH_MS = 250;

const countFormat = new Intl.NumberFormat();

/** A revision that bumps at most every REFRESH_MS, when something changed. */
function createRefresh() {
  const [revision, setRevision] = createSignal(0);
  let isDirty = false;
  const timer = setInterval(() => {
    if (isDirty) {
      isDirty = false;
      setRevision((value) => value + 1);
    }
  }, REFRESH_MS);
  onCleanup(() => clearInterval(timer));
  return { revision, markDirty: () => (isDirty = true), now: () => setRevision((value) => value + 1) };
}

/** The add dialog opens on ⌘/Ctrl+N, and on a paste outside a text field. */
function createAddOpener(isMac: boolean) {
  const [initial, setInitial] = createSignal<string | null>(null);
  const isTextField = (target: EventTarget | null) =>
    target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
  const onKey = (event: KeyboardEvent) => {
    if (event.key === "n" && (isMac ? event.metaKey : event.ctrlKey) && initial() === null) {
      event.preventDefault();
      setInitial("");
    }
  };
  const onPaste = (event: ClipboardEvent) => {
    const text = event.clipboardData?.getData("text/plain").trim() ?? "";
    if (text !== "" && !isTextField(event.target) && initial() === null) {
      event.preventDefault();
      setInitial(text);
    }
  };
  document.addEventListener("keydown", onKey);
  document.addEventListener("paste", onPaste);
  onCleanup(() => {
    document.removeEventListener("keydown", onKey);
    document.removeEventListener("paste", onPaste);
  });
  return { initial, open: (text: string) => setInitial(text), close: () => setInitial(null) };
}

/** Unix seconds, updated often enough for "12 min ago". */
function createClock() {
  const [now, setNow] = createSignal(Date.now() / 1000);
  const timer = setInterval(() => setNow(Date.now() / 1000), 30_000);
  onCleanup(() => clearInterval(timer));
  return now;
}

export function JobsView(props: { transport: EngineTransport }) {
  const api = new EngineApi(props.transport);
  const table = new JobTable();
  const refresh = createRefresh();
  const now = createClock();
  const [failure, setFailure] = createSignal<string | null>(null);
  const sync = new JobSync(api, table, refresh.markDirty);
  onCleanup(() => sync.stop());
  sync.start(props.transport).catch((error: unknown) => setFailure(`Bitwire couldn't load your downloads: ${describe(error)}`));
  const run = commandRunner(api, setFailure);
  const sort = (next: Sort | null) => {
    table.setSort(next);
    refresh.now();
  };
  const count = () => (refresh.revision(), table.size);
  const isMac = /mac/i.test(navigator.platform);
  const base = sizeBase(navigator.platform);
  const adder = createAddOpener(isMac);
  const [reveal, setReveal] = createSignal<string[]>([]);
  const added = (jobs: JobView[]) => {
    adder.close();
    setReveal(jobs.map((job) => job.id));
  };
  return (
    <>
      <Title count={count()} onAdd={() => adder.open("")} />
      <Show when={failure()}>{(message) => <Banner severity="danger">{message()}</Banner>}</Show>
      <Show when={count() > 0} fallback={<EmptyState onAdd={() => adder.open("")} />}>
        <JobList table={table} revision={refresh.revision} now={now} sizeBase={base} isMac={isMac} onCommand={run} onSort={sort} reveal={reveal} />
      </Show>
      <Show when={adder.initial() !== null}>
        <AddDialog api={api} initial={adder.initial() ?? ""} sizeBase={base} isMac={isMac} onClose={adder.close} onAdded={added} />
      </Show>
    </>
  );
}

/** Pause or resume; a failure shows in the banner until the next success. */
function commandRunner(api: EngineApi, setFailure: (message: string | null) => void) {
  return (command: Command, ids: string[]) => {
    const call = command === "pause" ? api.jobPause({ ids }) : api.jobResume({ ids });
    const what = ids.length === 1 ? "the download" : `${ids.length} downloads`;
    call.then(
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
