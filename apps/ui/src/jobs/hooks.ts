// The job view's timers and window-wide input.

import { type Accessor, createMemo, createSignal, onCleanup } from "solid-js";

import type { EngineApi, JobView } from "../engine/rpc.gen";
import { copier } from "../detail/copy";
import type { Shell } from "../shell";
import { isAvailable, type JobAction } from "./actions";
import { type Command } from "./commands";
import { urlCopy } from "./clipboard";
import { commandRunner } from "./failure";
import { planRemoval, type RemovalPlan } from "./removal";
import { fileRunner, type MoveAction, moveRunner, removalRunner } from "./runners";
import type { WithRows } from "./selectedRows";
import type { JobTable, Row } from "./table";

/** Visible rows refresh at 4 Hz (FEATURES §5 "Live updates"). */
const REFRESH_MS = 250;

/** A revision that bumps at most every REFRESH_MS, when something changed. */
export function createRefresh() {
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
export function createClock() {
  const [now, setNow] = createSignal(Date.now() / 1000);
  const timer = setInterval(() => setNow(Date.now() / 1000), 30_000);
  onCleanup(() => clearInterval(timer));
  return now;
}

/** What the window does itself for an action: ask first, or work on the rows it holds. */
export interface Handlers {
  remove: (ids: string[]) => void;
  redownload: (ids: string[]) => void;
  edit: (ids: string[]) => void;
  addChecksum: (ids: string[]) => void;
  copy: (ids: string[]) => void;
}

const MOVES: ReadonlySet<JobAction> = new Set(["moveTop", "moveBottom", "moveToQueue"]);

/** Sends each action where it is done: the engine, the shell for files, or `handlers` for the questions and the clipboard. */
/** Actions that lose a job's data or the job: they act only on jobs the list has drawn, never on a selected job a new filter hid before the list marked it. */
const DESTRUCTIVE: ReadonlySet<JobAction> = new Set(["cancel", "remove", "restart"]);

export function onlyShown(window: { rows: { isRead: (id: string) => boolean } }, run: ActionRun): ActionRun {
  return (action, ids, queue) => run(action, DESTRUCTIVE.has(action) ? ids.filter((id) => window.rows.isRead(id)) : ids, queue);
}

type ActionRun = (action: JobAction, ids: string[], queue?: string) => void;

export function actionRunner(api: EngineApi, shell: Shell, handlers: Handlers) {
  const command = commandRunner(api);
  const file = fileRunner(shell);
  const move = moveRunner(api);
  const ask: Partial<Record<JobAction, (ids: string[]) => void>> = {
    cancel: handlers.remove,
    remove: handlers.remove,
    restart: handlers.redownload,
    edit: handlers.edit,
    addChecksum: handlers.addChecksum,
    copy: handlers.copy,
  };
  return (action: JobAction, ids: string[], queue?: string) => {
    if (ids.length === 0) {
      return;
    }
    if (action === "open" || action === "reveal") {
      void file(action, ids);
    } else if (MOVES.has(action)) {
      void move(action as MoveAction, ids, queue);
    } else {
      (ask[action] ?? ((all: string[]) => command(action as Command, all)))(ids);
    }
  };
}

/** The backstop: engine actions do nothing while the list is dimmed, though the controls already show it. */
export function whileConnected(isDimmed: () => boolean, run: (action: JobAction, ids: string[], queue?: string) => void) {
  return (action: JobAction, ids: string[], queue?: string) => {
    if (isAvailable(action, isDimmed())) {
      run(action, ids, queue);
    }
  };
}

/** Where the rows of the jobs an action names come from, and whether the list shows a job marked as no longer matching. */
export interface JobRows {
  withRows: WithRows;
  isOutside: (id: string) => boolean;
}

/** The removal question: the jobs it is about while it is open, every one named, and what confirming does. */
export function createRemoval(api: EngineApi, jobs: JobRows) {
  const [plan, setPlan] = createSignal<RemovalPlan | null>(null);
  const remove = removalRunner(api);
  return {
    plan,
    ask: (ids: string[]) => jobs.withRows(ids, (rows) => setPlan(planRemoval(rows, jobs.isOutside))),
    close: () => setPlan(null),
    confirm: (asked: RemovalPlan, checked: ReadonlySet<string>) => void remove(asked, checked),
  };
}

/** The questions and the clipboard copy the actions lead to, and what hands each its jobs. */
export function createDialogs(api: EngineApi, table: JobTable, list: { revision: Accessor<number>; jobs: JobRows }) {
  const { revision } = list;
  const removal = createRemoval(api, list.jobs);
  const redownload = createRedownload(api, list.jobs.withRows);
  const edit = createEdit(table, revision);
  const copy = copier();
  const copyUrls = (ids: string[]) =>
    list.jobs.withRows(ids, (rows) => {
      const { text, what } = urlCopy(rows);
      void copy(text, what);
    });
  const handlers: Handlers = { remove: removal.ask, redownload: redownload.ask, edit: edit.ask, addChecksum: edit.askChecksum, copy: copyUrls };
  return { removal, redownload, edit, handlers };
}

/** The field the edit sheet opens on. */
export type EditFocus = "name" | "checksum";

/** The edit sheet: the unfinished jobs it is about while it is open, as the table has them now, and the field it opens on. A job the table lost stays as it was last seen, and `gone` names it. */
export function createEdit(table: JobTable, revision: Accessor<number>) {
  const [ids, setIds] = createSignal<readonly string[] | null>(null);
  const [focus, setFocus] = createSignal<EditFocus>("name");
  const seen = new Map<string, JobView>();
  const jobs = createMemo(
    () => {
      const asked = ids();
      revision();
      return asked === null ? null : asked.flatMap((id) => seenJob(table, seen, id));
    },
    null,
    { equals: sameJobs },
  );
  const open = (opened: string[], field: EditFocus) => {
    setFocus(field);
    seen.clear();
    setIds(opened);
  };
  const gone = createMemo(() => (revision(), (ids() ?? []).filter((id) => table.row(id) === undefined)), [], { equals: (before, after) => before.join() === after.join() });
  return {
    jobs,
    gone,
    focus,
    ask: (opened: string[]) => open(opened, "name"),
    askChecksum: (opened: string[]) => open(opened, "checksum"),
    close: () => setIds(null),
  };
}

function seenJob(table: JobTable, seen: Map<string, JobView>, id: string): JobView[] {
  const job = table.row(id)?.job ?? seen.get(id);
  if (job === undefined) {
    return [];
  }
  seen.set(id, job);
  return [job];
}

function sameJobs(before: readonly JobView[] | null, after: readonly JobView[] | null): boolean {
  return before === after || (before !== null && after !== null && before.length === after.length && before.every((job, index) => job === after[index]));
}

/** The re-download question: the jobs it is about while it is open, every one named, and what confirming does. */
export function createRedownload(api: EngineApi, withRows: WithRows) {
  const [rows, setRows] = createSignal<readonly Row[] | null>(null);
  const command = commandRunner(api);
  return {
    rows,
    ask: (ids: string[]) => withRows(ids, setRows),
    close: () => setRows(null),
    confirm: (asked: readonly Row[]) => command("restart", asked.map((row) => row.job.id)),
  };
}
