// The job view's timers and window-wide input.

import { createSignal, onCleanup } from "solid-js";

import type { EngineApi, JobView } from "../engine/rpc.gen";
import { copier } from "../detail/copy";
import type { Shell } from "../shell";
import { isAvailable, type JobAction } from "./actions";
import { type Command } from "./commands";
import { urlCopy } from "./clipboard";
import { commandRunner } from "./failure";
import { planRemoval, type RemovalPlan } from "./removal";
import { fileRunner, type MoveAction, moveRunner, removalRunner } from "./runners";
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

/** The add dialog opens on ⌘/Ctrl+N, and on a paste outside a text field. */
export function createAddOpener(isMac: boolean) {
  const [initial, setInitial] = createSignal<string | null>(null);
  const [queue, setQueue] = createSignal<string | undefined>(undefined);
  /** `queue` preselects that queue; any other way of opening leaves the dialog's own choice. */
  const open = (text: string, preset?: string) => {
    setQueue(preset);
    setInitial(text);
  };
  const isTextField = (target: EventTarget | null) =>
    target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(target.tagName));
  const onKey = (event: KeyboardEvent) => {
    if (event.key === "n" && (isMac ? event.metaKey : event.ctrlKey) && initial() === null) {
      event.preventDefault();
      open("");
    }
  };
  const onPaste = (event: ClipboardEvent) => {
    const text = event.clipboardData?.getData("text/plain").trim() ?? "";
    if (text !== "" && !isTextField(event.target) && initial() === null) {
      event.preventDefault();
      open(text);
    }
  };
  document.addEventListener("keydown", onKey);
  document.addEventListener("paste", onPaste);
  onCleanup(() => {
    document.removeEventListener("keydown", onKey);
    document.removeEventListener("paste", onPaste);
  });
  return { initial, queue, open, close: () => setInitial(null) };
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

/** The removal question: the jobs it is about while it is open, and what confirming does. */
export function createRemoval(api: EngineApi, table: JobTable) {
  const [plan, setPlan] = createSignal<RemovalPlan | null>(null);
  const remove = removalRunner(api);
  return {
    plan,
    ask: (ids: string[]) => setPlan(planRemoval(ids.flatMap((id) => table.row(id) ?? []))),
    close: () => setPlan(null),
    confirm: (asked: RemovalPlan, checked: ReadonlySet<string>) => void remove(asked, checked),
  };
}

/** The questions and the clipboard copy the actions lead to, and what hands each its jobs. */
export function createDialogs(api: EngineApi, table: JobTable) {
  const removal = createRemoval(api, table);
  const redownload = createRedownload(api, table);
  const edit = createEdit(table);
  const copy = copier();
  const copyUrls = (ids: string[]) => {
    const { text, what } = urlCopy(ids.flatMap((id) => table.row(id) ?? []));
    void copy(text, what);
  };
  const handlers: Handlers = { remove: removal.ask, redownload: redownload.ask, edit: edit.ask, addChecksum: edit.askChecksum, copy: copyUrls };
  return { removal, redownload, edit, handlers };
}

/** The field the edit sheet opens on. */
export type EditFocus = "name" | "checksum";

/** The edit sheet: the unfinished jobs it is about while it is open, and the field it opens on. */
export function createEdit(table: JobTable) {
  const [jobs, setJobs] = createSignal<readonly JobView[] | null>(null);
  const [focus, setFocus] = createSignal<EditFocus>("name");
  const open = (ids: string[], field: EditFocus) => {
    setFocus(field);
    setJobs(ids.flatMap((id) => table.row(id)?.job ?? []));
  };
  return {
    jobs,
    focus,
    ask: (ids: string[]) => open(ids, "name"),
    askChecksum: (ids: string[]) => open(ids, "checksum"),
    close: () => setJobs(null),
  };
}

/** The re-download question: the jobs it is about while it is open, and what confirming does. */
export function createRedownload(api: EngineApi, table: JobTable) {
  const [rows, setRows] = createSignal<readonly Row[] | null>(null);
  const command = commandRunner(api);
  return {
    rows,
    ask: (ids: string[]) => setRows(ids.flatMap((id) => table.row(id) ?? [])),
    close: () => setRows(null),
    confirm: (asked: readonly Row[]) => command("restart", asked.map((row) => row.job.id)),
  };
}
