// The add dialog's live state: what was typed, each entry's probe, the folder.

import { createSignal } from "solid-js";

import type { EngineApi, JobView } from "../engine/rpc.gen";
import { addFailure } from "./addFailure";
import { createEntries, createSelection, type FindJob } from "./entries";
import { createFolderField } from "./folderField";
import { blocksAdding, submit, toAdd } from "./model";

export function createAddForm(api: EngineApi, initial: string, findJob: FindJob) {
  const list = createEntries(api, initial, findJob);
  const field = createFolderField();
  const [failure, setFailure] = createSignal<string | null>(null);
  const [isSubmitting, setSubmitting] = createSignal(false);
  const isReady = () => toAdd(list.entries()).length > 0 && !list.entries().some(blocksAdding);
  const canSubmit = () => isReady() && field.isFolderValid() && !isSubmitting();
  const send = async (isPaused: boolean, chosenQueue: () => Promise<string | undefined>): Promise<JobView[] | undefined> => {
    setSubmitting(true);
    try {
      const submission = { entries: list.entries(), folder: field.folder(), isPaused };
      const jobs = await submit(api, { ...submission, queue: await chosenQueue() });
      setFailure(null);
      return jobs;
    } catch (error: unknown) {
      setFailure(addFailure(error));
      return undefined;
    } finally {
      setSubmitting(false);
    }
  };
  return { ...list, ...createSelection(list.entries), ...field, failure, canSubmit, send };
}

export type AddForm = ReturnType<typeof createAddForm>;
