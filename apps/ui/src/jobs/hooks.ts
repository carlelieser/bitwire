// The job view's timers and window-wide input.

import { createSignal, onCleanup } from "solid-js";

import type { EngineApi } from "../engine/rpc.gen";
import type { Shell } from "../shell";
import type { JobAction } from "./actions";
import { commandRunner } from "./failure";
import { fileRunner } from "./runners";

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

/** Sends each action where it is done: the engine, or the shell for files. */
export function actionRunner(api: EngineApi, shell: Shell) {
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
    command(action, ids);
  };
}
