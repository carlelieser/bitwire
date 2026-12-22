// The add dialog's entries: parsed from the typed text, each probed once.

import { createSignal, onCleanup } from "solid-js";

import type { EngineApi, JobView } from "../engine/rpc.gen";
import { checking, type DuplicateChoice, type Entry, parseInputs, probed, publishedChecksum } from "./model";
import { probeFailure } from "./probeFailure";

/** Typing settles this long before the dialog probes what changed. */
const PROBE_DELAY_MS = 300;

/** The job that already has an input, if any. */
export type FindJob = (input: string) => JobView | undefined;

type Update = (input: string, change: (entry: Entry) => Entry) => void;

/** What a person does to one row. */
function entryEdits(update: Update) {
  const toggle = (input: string) => update(input, (entry) => ({ ...entry, isChecked: !entry.isChecked }));
  const choose = (input: string, choice: DuplicateChoice) =>
    update(input, (entry) => (entry.duplicate === undefined ? entry : { ...entry, duplicate: { ...entry.duplicate, choice } }));
  const setName = (input: string, name: string) => update(input, (entry) => ({ ...entry, name }));
  const setChecksum = (input: string, checksum: string) => update(input, (entry) => ({ ...entry, checksum }));
  const usePublished = (input: string) =>
    update(input, (entry) => {
      const published = publishedChecksum(entry)?.checksum;
      return published === undefined ? entry : { ...entry, checksum: published, usedPublished: published };
    });
  return { toggle, choose, setName, setChecksum, usePublished };
}

/** The row whose name and checksum show: the one picked, or the only one. */
export function createSelection(entries: () => readonly Entry[]) {
  const [picked, select] = createSignal<string | undefined>(undefined);
  const selected = () => {
    const all = entries();
    return all.find((entry) => entry.input === picked()) ?? (all.length === 1 ? all[0] : undefined);
  };
  return { selected, select };
}

/** Entries parsed from the text, each probed once; editing re-parses after a pause. */
export function createEntries(api: EngineApi, initial: string, findJob: FindJob) {
  const [text, setText] = createSignal(initial);
  const [entries, setEntries] = createSignal<Entry[]>([]);
  const [rejected, setRejected] = createSignal<string[]>([]);
  const update: Update = (input, change) => setEntries((all) => all.map((entry) => (entry.input === input ? change(entry) : entry)));
  const probe = (input: string) => {
    update(input, (entry) => probed(entry, { kind: "checking" }));
    api.jobProbe({ input }).then(
      (result) => update(input, (entry) => probed(entry, { kind: "ready", probe: result })),
      (error: unknown) => update(input, (entry) => probed(entry, { kind: "failed", reason: probeFailure(error) })),
    );
  };
  const parse = () => {
    const parsed = parseInputs(text());
    const known = new Map(entries().map((entry) => [entry.input, entry]));
    setEntries(parsed.inputs.map((input) => known.get(input) ?? checking(input, findJob(input))));
    setRejected(parsed.rejected);
    parsed.inputs.filter((input) => !known.has(input)).forEach(probe);
  };
  let timer: ReturnType<typeof setTimeout> | undefined;
  const edit = (next: string) => {
    setText(next);
    clearTimeout(timer);
    timer = setTimeout(parse, PROBE_DELAY_MS);
  };
  onCleanup(() => clearTimeout(timer));
  parse();
  /** Adds lines to what is typed, and checks them at once. */
  const append = (more: string) => {
    clearTimeout(timer);
    setText(`${text().trimEnd()}\n${more}`);
    parse();
  };
  return { text, edit, append, entries, rejected, probe, ...entryEdits(update) };
}
