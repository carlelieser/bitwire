// The add dialog's live state: what was typed, each entry's probe, the folder.

import { createSignal } from "solid-js";

import { CATEGORY_REFUSED } from "../category/refusal";
import type { EngineApi } from "../engine/rpc.gen";
import { addRefusal } from "./addRefusal";
import { createEntries, createSelection, type FindJob } from "./entries";
import { createFolderField } from "./folderField";
import { blocksAdding, type Entry, toAdd } from "./model";
import { type AddPlugins, NO_PLUGINS } from "./pluginForms";
import { type Added, submit } from "./submit";

/** Makes the dialog's plugin sections over its rows; none without plugins. */
export type PluginsFor = (entries: () => readonly Entry[]) => AddPlugins;

export function createAddForm(api: EngineApi, initial: string, findJob: FindJob, pluginsFor?: PluginsFor) {
  const list = createEntries(api, initial, findJob);
  const plugins = pluginsFor?.(list.entries) ?? NO_PLUGINS;
  const field = createFolderField(() => list.forgetOverwrites());
  const [failure, setFailure] = createSignal<string | null>(null);
  const [isSubmitting, setSubmitting] = createSignal(false);
  const isBlocked = (entry: Entry) => blocksAdding(entry) || plugins.blocker(entry) !== undefined;
  const isReady = () => toAdd(list.entries()).length > 0 && !list.entries().some(isBlocked) && !plugins.blocksShared();
  const canSubmit = () => isReady() && field.isFolderValid() && !isSubmitting();
  const refuse = (error: unknown) => {
    if (plugins.refuse(error)) {
      setFailure(null);
      return;
    }
    const refusal = addRefusal(error);
    setFailure(refusal.alert ?? null);
    if (refusal.row !== undefined) {
      list.refuse(refusal.row.input, refusal.row.refusals);
    }
    if (refusal.category !== undefined) {
      list.refuseCategory(refusal.category.input, CATEGORY_REFUSED);
    }
  };
  const send = async (isPaused: boolean, chosenQueue: () => Promise<string | undefined>): Promise<Added | undefined> => {
    setSubmitting(true);
    try {
      const submission = { entries: list.entries(), folder: field.folder(), isPaused, pluginFields: plugins.fieldsOf };
      const added = await submit(api, { ...submission, queue: await chosenQueue() });
      setFailure(null);
      list.scrub();
      return added;
    } catch (error: unknown) {
      refuse(error);
      return undefined;
    } finally {
      setSubmitting(false);
    }
  };
  return { ...list, ...createSelection(list.entries), ...field, failure, canSubmit, send, plugins };
}

export type AddForm = ReturnType<typeof createAddForm>;
