// The job view's timers and window-wide input.

import { createSignal, onCleanup } from "solid-js";

import type { EngineApi, JobView } from "../engine/rpc.gen";
import { toasts, type ToastQueue } from "../components/toasts";
import { copier } from "../detail/copy";
import type { EngineTransport } from "../engine/transport";
import type { Shell } from "../shell";
import { isAvailable, type JobAction, sizeLimit } from "./actions";
import { createEdit } from "./editSession";
import { allGoneText, readFailedText, readJobsById, showOverCap } from "./byId";
import { type Command } from "./commands";
import { urlCopy } from "./clipboard";
import { commandRunner, heldCommandRunner } from "./failure";
import { planRemoval, type RemovalPlan } from "./removal";
import { createJobReader, type JobReader } from "./reader";
import { type FileAction, fileReader, type MoveAction, moveRunner, removalRunner } from "./runners";
import type { JobTable } from "./table";
import type { NameOf } from "./unknownOutcome";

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
  /** Opens or reveals the files. */
  files: (action: FileAction, ids: string[]) => void;
  /** A listed job's name, for an action whose outcome is unknown (P-122). */
  nameOf?: NameOf;
}

const MOVES: ReadonlySet<JobAction> = new Set(["moveTop", "moveBottom", "moveToQueue"]);

/** Sends each action where it is done: the engine, the shell for files, or `handlers` for the questions and the clipboard. */
export function actionRunner(api: EngineApi, handlers: Handlers) {
  const command = commandRunner(api, toasts, handlers.nameOf);
  const move = moveRunner(api, { nameOf: handlers.nameOf });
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
      handlers.files(action, ids);
    } else if (sizeLimit(action, ids.length).isDisabled) {
      showOverCap();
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
    /** Why the engine refused, or `undefined` when it did as asked. */
    confirm: (asked: RemovalPlan, checked: ReadonlySet<string>) => remove(asked, checked),
  };
}

/** Reads the jobs by id and puts their URLs on the clipboard, one per line. */
export function urlCopier(reader: Pick<JobReader, "jobs">, copy: ReturnType<typeof copier> = copier(), queue: ToastQueue = toasts) {
  return async (ids: string[]) => {
    try {
      const jobs = await reader.jobs(ids);
      if (jobs.length === 0) {
        queue.show({ message: allGoneText("copy") });
        return;
      }
      const { text, what } = urlCopy(jobs);
      await copy(text, what);
    } catch (error) {
      queue.show({ message: readFailedText("copy the URL of", ids.length, error) });
    }
  };
}

/** What the dialogs and the actions that read jobs need of the window. */
export interface DialogDeps {
  api: EngineApi;
  transport: Pick<EngineTransport, "listen">;
  table: JobTable;
  shell: Shell;
  isDimmed: () => boolean;
}

/** The questions and the clipboard copy the actions lead to, and what hands each its jobs. */
export function createDialogs(window: DialogDeps) {
  const { api, transport, table } = window;
  const reader = createJobReader(api, table, window.isDimmed);
  const removal = createRemoval(api, table);
  const redownload = createRedownload(api);
  const edit = createEdit(api, transport);
  const handlers: Handlers = { remove: removal.ask, redownload: redownload.ask, edit: edit.ask, addChecksum: edit.askChecksum, copy: (ids) => void urlCopier(reader)(ids), files: (action, ids) => void fileReader(reader, window.shell)(action, ids), nameOf: (id) => table.row(id)?.job.name };
  return { removal, redownload, edit, handlers };
}

/** The re-download question: the jobs it is about while it is open, read by id when it is asked, and what confirming does. */
export function createRedownload(api: EngineApi, queue: ToastQueue = toasts) {
  const [jobs, setJobs] = createSignal<readonly JobView[] | null>(null);
  const command = heldCommandRunner(api, queue);
  /** Counts the asks and closes, so an answer to an older one is dropped. */
  let turn = 0;
  return {
    jobs,
    ask: async (ids: string[]) => {
      const mine = ++turn;
      try {
        const read = await readJobsById(api, ids);
        if (mine !== turn) {
          return;
        }
        if (read.length === 0) {
          queue.show({ message: allGoneText("download again") });
          return;
        }
        setJobs(read);
      } catch (error) {
        if (mine === turn) {
          queue.show({ message: readFailedText("download again", ids.length, error) });
        }
      }
    },
    close: () => {
      turn += 1;
      setJobs(null);
    },
    confirm: (asked: readonly JobView[]) => command("restart", asked.map((job) => job.id)),
  };
}
