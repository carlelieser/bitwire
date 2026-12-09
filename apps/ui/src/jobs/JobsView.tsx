// The All view: title, the job list or its empty state, and job commands.

import { Download } from "lucide-solid";
import { createSignal, onCleanup, Show } from "solid-js";

import { Banner } from "../components";
import { EngineApi } from "../engine/rpc.gen";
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
  const run = (command: Command, ids: string[]) => {
    const call = command === "pause" ? api.jobPause({ ids }) : api.jobResume({ ids });
    const what = ids.length === 1 ? "the download" : `${ids.length} downloads`;
    call.then(
      () => setFailure(null),
      (error: unknown) => setFailure(`Bitwire couldn't ${command} ${what}: ${describe(error)}`),
    );
  };
  const sort = (next: Sort | null) => {
    table.setSort(next);
    refresh.now();
  };
  const count = () => (refresh.revision(), table.size);
  return (
    <>
      <header class="job-list-title">
        <h1>All</h1>
        <span class="count numeric">· {countFormat.format(count())}</span>
      </header>
      <Show when={failure()}>{(message) => <Banner severity="danger">{message()}</Banner>}</Show>
      <Show when={count() > 0} fallback={<EmptyState />}>
        <JobList table={table} revision={refresh.revision} now={now} sizeBase={sizeBase(navigator.platform)} isMac={/mac/i.test(navigator.platform)} onCommand={run} onSort={sort} />
      </Show>
    </>
  );
}

function EmptyState() {
  return (
    <div class="empty-state">
      <Download size={20} stroke-width={1.75} aria-hidden={true} />
      <p>No downloads yet</p>
    </div>
  );
}

function describe(error: unknown): string {
  if (typeof error === "string" && error.length > 0) {
    return error;
  }
  return error instanceof Error ? error.message : "the engine gave no reason.";
}
