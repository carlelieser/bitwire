// The job view's timers and window-wide input.

import { createSignal, onCleanup } from "solid-js";

import type { EngineApi } from "../engine/rpc.gen";
import type { Shell } from "../shell";
import type { JobAction } from "./actions";
import { commandRunner } from "./failure";
import { planRemoval, type RemovalPlan } from "./removal";
import { fileRunner, removalRunner } from "./runners";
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
export function createClock() {
  const [now, setNow] = createSignal(Date.now() / 1000);
  const timer = setInterval(() => setNow(Date.now() / 1000), 30_000);
  onCleanup(() => clearInterval(timer));
  return now;
}

/** The questions asked before an action runs. */
export interface Asks {
  remove: (ids: string[]) => void;
  redownload: (ids: string[]) => void;
}

/** Sends each action where it is done: the engine, the shell for files, or `asks` for the questions. */
export function actionRunner(api: EngineApi, shell: Shell, asks: Asks) {
  const command = commandRunner(api);
  const file = fileRunner(shell);
  return (action: JobAction, ids: string[]) => {
    if (ids.length === 0) {
      return;
    }
    if (action === "open" || action === "reveal") {
      void file(action, ids);
      return;
    }
    if (action === "cancel" || action === "remove") {
      asks.remove(ids);
      return;
    }
    if (action === "restart") {
      asks.redownload(ids);
      return;
    }
    command(action, ids);
  };
}

/** Engine actions do nothing while the list is dimmed; files can still be opened and revealed. */
export function whileConnected(isDimmed: () => boolean, run: (action: JobAction, ids: string[]) => void) {
  return (action: JobAction, ids: string[]) => {
    if (!isDimmed() || action === "open" || action === "reveal") {
      run(action, ids);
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
