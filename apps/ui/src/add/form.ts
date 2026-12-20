// The add dialog's live state: what was typed, each entry's probe, the folder.

import { createSignal, onCleanup } from "solid-js";

import type { EngineApi, JobView } from "../engine/rpc.gen";
import { checking, type DuplicateChoice, type Entry, isAbsoluteFolder, parseInputs, probed, reason, submit, toAdd } from "./model";

/** Typing settles this long before the dialog probes what changed. */
const PROBE_DELAY_MS = 300;

/** The job that already has an input, if any. */
export type FindJob = (input: string) => JobView | undefined;

/** Entries parsed from the text, each probed once; editing re-parses after a pause. */
function createEntries(api: EngineApi, initial: string, findJob: FindJob) {
  const [text, setText] = createSignal(initial);
  const [entries, setEntries] = createSignal<Entry[]>([]);
  const [rejected, setRejected] = createSignal<string[]>([]);
  const update = (input: string, change: (entry: Entry) => Entry) =>
    setEntries((all) => all.map((entry) => (entry.input === input ? change(entry) : entry)));
  const probe = (input: string) => {
    update(input, (entry) => probed(entry, { kind: "checking" }));
    api.jobProbe({ input }).then(
      (result) => update(input, (entry) => probed(entry, { kind: "ready", probe: result })),
      (error: unknown) => update(input, (entry) => probed(entry, { kind: "failed", reason: reason(error) })),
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
  const toggle = (input: string) => update(input, (entry) => ({ ...entry, isChecked: !entry.isChecked }));
  const choose = (input: string, choice: DuplicateChoice) =>
    update(input, (entry) => (entry.duplicate === undefined ? entry : { ...entry, duplicate: { ...entry.duplicate, choice } }));
  return { text, edit, entries, rejected, toggle, choose, probe };
}

export function createAddForm(api: EngineApi, initial: string, findJob: FindJob) {
  const list = createEntries(api, initial, findJob);
  const [folder, setFolder] = createSignal("");
  const [failure, setFailure] = createSignal<string | null>(null);
  const [isSubmitting, setSubmitting] = createSignal(false);
  const isFolderValid = () => folder().trim() === "" || isAbsoluteFolder(folder());
  const canSubmit = () => toAdd(list.entries()).length > 0 && isFolderValid() && !isSubmitting();
  const send = async (isPaused: boolean, chosenQueue: () => Promise<string | undefined>): Promise<JobView[] | undefined> => {
    setSubmitting(true);
    try {
      const submission = { entries: list.entries(), folder: folder(), isPaused };
      const jobs = await submit(api, { ...submission, queue: await chosenQueue() });
      setFailure(null);
      return jobs;
    } catch (error: unknown) {
      setFailure(reason(error));
      return undefined;
    } finally {
      setSubmitting(false);
    }
  };
  return { ...list, folder, setFolder, failure, isFolderValid, canSubmit, send };
}

export type AddForm = ReturnType<typeof createAddForm>;
