// The add dialog's live state: what was typed, each entry's probe, the folder.

import { createSignal } from "solid-js";

import { reasonOf } from "../engine/errors";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { requestRefusal } from "../request/model";
import { createEntries, createSelection, type FindJob } from "./entries";
import { createFolderField } from "./folderField";
import { AddFailure, blocksAdding, submit, toAdd } from "./model";

export function createAddForm(api: EngineApi, initial: string, findJob: FindJob) {
  const list = createEntries(api, initial, findJob);
  const field = createFolderField();
  const [failure, setFailure] = createSignal<string | null>(null);
  const [isSubmitting, setSubmitting] = createSignal(false);
  const isReady = () => toAdd(list.entries()).length > 0 && !list.entries().some(blocksAdding);
  const canSubmit = () => isReady() && field.isFolderValid() && !isSubmitting();
  /** A refused option goes under its field on the rows it concerned; anything else is the dialog's alert. Rows an earlier call added are done. */
  const refuse = (error: unknown) => {
    const failure = error instanceof AddFailure ? error : undefined;
    const cause = failure?.cause ?? error;
    list.drop((failure?.added ?? []).map((job) => job.input));
    const refusals = requestRefusal(cause);
    if (refusals === undefined) {
      setFailure(reasonOf(cause));
      return;
    }
    list.refuse((failure?.failed ?? []).map((entry) => entry.input), refusals);
    setFailure(null);
  };
  const send = async (isPaused: boolean, chosenQueue: () => Promise<string | undefined>): Promise<JobView[] | undefined> => {
    setSubmitting(true);
    try {
      const submission = { entries: list.entries(), folder: field.folder(), isPaused };
      const jobs = await submit(api, { ...submission, queue: await chosenQueue() });
      setFailure(null);
      list.scrub();
      return jobs;
    } catch (error: unknown) {
      refuse(error);
      return undefined;
    } finally {
      setSubmitting(false);
    }
  };
  return { ...list, ...createSelection(list.entries), ...field, failure, canSubmit, send };
}

export type AddForm = ReturnType<typeof createAddForm>;
