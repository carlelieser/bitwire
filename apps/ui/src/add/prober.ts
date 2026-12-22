// Probing the add dialog's entries: each answer is applied to its row, an
// answer to an older probe of the same row is ignored, and options that change
// what a probe sends probe the row again once typing settles.

import { onCleanup } from "solid-js";

import type { EngineApi } from "../engine/rpc.gen";
import { blankDraft, requestParams, requestRefusal } from "../request/model";
import { type Entry, probed } from "./model";
import { probeFailure } from "./probeFailure";

/** Typing settles this long before the dialog probes what changed. */
export const PROBE_DELAY_MS = 300;

export type Update = (input: string, change: (entry: Entry) => Entry) => void;

/** A failed probe: the engine's refusal of an option stays on the row; any other failure fails it. */
function failedProbe(entry: Entry, error: unknown): Entry {
  const refusals = requestRefusal(error);
  return refusals === undefined ? probed(entry, { kind: "failed", reason: probeFailure(error) }) : { ...probed(entry, { kind: "refused" }), refusals };
}

export function createProber(api: EngineApi, entries: () => readonly Entry[], update: Update) {
  /** The probe each input is waiting on. */
  const latest = new Map<string, number>();
  const probe = (input: string) => {
    const run = (latest.get(input) ?? 0) + 1;
    latest.set(input, run);
    const options = requestParams(entries().find((entry) => entry.input === input)?.request ?? blankDraft());
    const isLatest = () => latest.get(input) === run;
    update(input, (entry) => probed(entry, { kind: "checking" }));
    api.jobProbe({ input, ...(options === undefined ? {} : { options }) }).then(
      (result) => isLatest() && update(input, (entry) => ({ ...probed(entry, { kind: "ready", probe: result }), refusals: {} })),
      (error: unknown) => isLatest() && update(input, (entry) => failedProbe(entry, error)),
    );
  };
  const timers = new Map<string, ReturnType<typeof setTimeout>>();
  const reprobe = (input: string) => {
    clearTimeout(timers.get(input));
    timers.set(input, setTimeout(() => probe(input), PROBE_DELAY_MS));
  };
  onCleanup(() => timers.forEach((pending) => clearTimeout(pending)));
  return { probe, reprobe };
}
