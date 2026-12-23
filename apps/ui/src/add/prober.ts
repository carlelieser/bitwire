// Probing the add dialog's entries: each answer is applied to its row, an
// answer to an older probe of the same row is ignored, and options that change
// what a probe sends probe the row again once typing settles. A row that is
// gone or that the engine has refused since is not probed for what came before.

import { onCleanup } from "solid-js";

import type { EngineApi } from "../engine/rpc.gen";
import { blankDraft, hasWholeSignIn, probeParams, typedHeaders, typedSignIn } from "../request/model";
import { placeOf, refusalAt } from "../request/refusal";
import { type Entry, probed, refusedStatus } from "./model";
import { hostBusy, isSignInNeeded, probeFailure } from "./probeFailure";
import { createProbeQueue } from "./probeQueue";

/** Typing settles this long before the dialog probes what changed. */
export const PROBE_DELAY_MS = 300;

export type Update = (input: string, change: (entry: Entry) => Entry) => void;

/** A failed probe: the refusal of an option stays on the row, whose own the probe's `options` are; a busy host leaves it checked; any other failure fails it. */
function failedProbe(entry: Entry, error: unknown): Entry {
  const busy = hostBusy(error);
  if (busy !== undefined) {
    return probed(entry, { kind: "busy", reason: busy });
  }
  const place = placeOf(error);
  const failed = { kind: "failed", reason: probeFailure(error), ...(isSignInNeeded(error) ? { needsSignIn: true } : {}) } as const;
  return place === undefined ? probed(entry, failed) : { ...probed(entry, refusedStatus(entry)), refusals: refusalAt({ ...place, scope: "own" }, typedHeaders(entry.request)) };
}

/** The sign-in a probe carries: the typed one when the person asked and it is whole, or when an earlier probe sent it and it has not been edited since. */
function signInFor(entry: Entry | undefined, isAsked: boolean) {
  const draft = entry?.request ?? blankDraft();
  const isSent = (isAsked && hasWholeSignIn(draft)) || entry?.isSignInProbed === true;
  return isSent ? typedSignIn(draft) : undefined;
}

/** What probing works with: the engine, a row read without tracking it, and a change to a row. */
interface ProbeContext {
  api: EngineApi;
  peek: (input: string) => Entry | undefined;
  update: Update;
}

/** One probe of a row: whether the person asked for it, and whether it is still the row's latest when its answer comes. */
interface RowProbe {
  input: string;
  isAsked: boolean;
  isLatest: () => boolean;
}

/** Sends the row's probe as the row is when its turn comes, and puts the answer on it while the probe is the row's latest. */
function sendProbe(context: ProbeContext, probe: RowProbe) {
  const { input, isLatest } = probe;
  const entry = context.peek(input);
  const credentials = signInFor(entry, probe.isAsked);
  const options = probeParams(entry?.request ?? blankDraft(), credentials);
  return context.api.jobProbe({ input, ...(options === undefined ? {} : { options }) }).then(
    (result) => isLatest() && context.update(input, (row) => ({ ...probed(row, { kind: "ready", probe: result }), refusals: {}, isSignInProbed: credentials !== undefined })),
    (error: unknown) => isLatest() && context.update(input, (row) => failedProbe(row, error)),
  );
}

/** The pause after typing before a row is probed again, one per row; a new one replaces the row's last. */
function createPauses() {
  const timers = new Map<string, ReturnType<typeof setTimeout>>();
  /** Stops the row's pause; whether one was running. */
  const stop = (input: string) => {
    const isWaiting = timers.has(input);
    clearTimeout(timers.get(input));
    timers.delete(input);
    return isWaiting;
  };
  const start = (input: string, run: () => void) => {
    stop(input);
    timers.set(
      input,
      setTimeout(() => {
        timers.delete(input);
        run();
      }, PROBE_DELAY_MS),
    );
  };
  onCleanup(() => timers.forEach((pending) => clearTimeout(pending)));
  return { start, stop };
}

/** `peek` reads a row without tracking it. */
export function createProber(api: EngineApi, peek: (input: string) => Entry | undefined, update: Update) {
  const context: ProbeContext = { api, peek, update };
  /** The probe each input is waiting on. */
  const latest = new Map<string, number>();
  const queue = createProbeQueue();
  const pauses = createPauses();
  /** Forgets what is waiting or in flight for a row, so no answer or timer of the past reaches it; whether an edit was still waiting for its probe. */
  const cancel = (input: string): boolean => {
    const isWaiting = pauses.stop(input);
    queue.drop(input);
    latest.set(input, (latest.get(input) ?? 0) + 1);
    return isWaiting;
  };
  /** A row's run moves only here and in `cancel`, each time with its waiting probe replaced or dropped at once, so a probe the queue sends is always its row's latest. */
  const start = (input: string, isAsked: boolean, isNew: boolean) => {
    update(input, (row) => probed(row, { kind: "checking" }));
    const run = (latest.get(input) ?? 0) + 1;
    latest.set(input, run);
    queue.send(input, () => sendProbe(context, { input, isAsked, isLatest: () => latest.get(input) === run }), !isNew);
  };
  /** Probes a row before those just pasted; its sign-in goes only when `isAsked`, an action of the person's, never for a pause in typing. */
  const probe = (input: string, isAsked = false) => start(input, isAsked, false);
  /** Probes a row that just arrived, after those before it. */
  const probeNew = (input: string) => start(input, false, true);
  const reprobe = (input: string) => pauses.start(input, () => probe(input));
  onCleanup(() => queue.clear());
  return { probe, probeNew, reprobe, cancel, show: queue.show };
}
