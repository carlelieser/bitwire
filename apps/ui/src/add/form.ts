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

/** What the dialog's plugin sections are made over: its rows, the one shown, and probing one again. */
export interface PluginRows {
  entries: () => readonly Entry[];
  shown: () => Entry | undefined;
  reprobe: (input: string) => void;
}

/** Makes the dialog's plugin sections over its rows; none without plugins. */
export type PluginsFor = (rows: PluginRows) => AddPlugins;

/** Puts a refused add where it belongs: under a plugin's field, under a row's own field, or in the dialog's alert. */
function refuser(plugins: AddPlugins, list: ReturnType<typeof createEntries>, setFailure: (message: string | null) => void) {
  return (error: unknown) => {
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
}

export function createAddForm(api: EngineApi, initial: string, findJob: FindJob, pluginsFor?: PluginsFor) {
  const list = createEntries(api, initial, findJob);
  const selection = createSelection(list.entries);
  const shown = () => (list.entries().length === 1 ? list.entries()[0] : selection.selected());
  const plugins = pluginsFor?.({ entries: list.entries, shown, reprobe: list.retry }) ?? NO_PLUGINS;
  const field = createFolderField(() => list.forgetOverwrites());
  const [failure, setFailure] = createSignal<string | null>(null);
  const [isSubmitting, setSubmitting] = createSignal(false);
  const isBlocked = (entry: Entry) => blocksAdding(entry) || plugins.blocker(entry) !== undefined;
  const isReady = () => toAdd(list.entries()).length > 0 && !list.entries().some(isBlocked) && !plugins.blocksShared();
  const canSubmit = () => isReady() && field.isFolderValid() && !isSubmitting();
  const refuse = refuser(plugins, list, setFailure);
  const send = async (isPaused: boolean, chosenQueue: () => Promise<string | undefined>): Promise<Added | undefined> => {
    setSubmitting(true);
    try {
      if (!(await plugins.prepare(toAdd(list.entries())))) {
        return undefined;
      }
      const submission = { entries: list.entries(), folder: field.folder(), isPaused, pluginFields: plugins.fieldsOf, callFields: plugins.callFields };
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
  return { ...list, ...selection, ...field, failure, canSubmit, send, plugins };
}

export type AddForm = ReturnType<typeof createAddForm>;
