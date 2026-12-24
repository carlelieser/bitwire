// The add dialog's live state: what was typed, each entry's probe, the folder.

import { createSignal } from "solid-js";

import { CATEGORY_REFUSED } from "../category/refusal";
import type { EngineApi } from "../engine/rpc.gen";
import { addRefusal } from "./addRefusal";
import { folderClaimOf, folderClaimWords } from "./folderClaim";
import { createEntries, createSelection, type FindJob } from "./entries";
import { createFolderField } from "./folderField";
import { blocksAdding, type Entry, toAdd } from "./model";
import { createPathRefusals, type PathRefusals } from "./pathRefusal";
import { nextWhere, type RowReader } from "./rows";
import { sizeShare } from "./space";
import { createTally } from "./tally";
import { type AddPlugins, NO_PLUGINS } from "./pluginForms";
import { type Added, submit } from "./submit";
import { torrentRows } from "./torrentGate";

/** What the dialog's plugin sections are made over: its rows, the one shown, and probing one again. */
export interface PluginRows {
  rows: RowReader;
  shown: () => Entry | undefined;
  reprobe: (input: string) => void;
}

/** Makes the dialog's plugin sections over its rows; none without plugins. */
export type PluginsFor = (rows: PluginRows) => AddPlugins;

/** Where a refused folder's words go, and the engine its torrent's name is read from. */
interface FolderRefuser {
  api: Pick<EngineApi, "jobGet">;
  refuse: (text: string) => void;
}

/** Puts a refused add where it belongs: under a plugin's field, under a row's own field, or in the dialog's alert. */
function refuser({ plugins, paths, folder }: { plugins: AddPlugins; paths: PathRefusals; folder: FolderRefuser }, list: ReturnType<typeof createEntries>, setFailure: (message: string | null) => void) {
  return (error: unknown) => {
    if (plugins.refuse(error)) {
      setFailure(null);
      return;
    }
    const claim = folderClaimOf(error);
    if (claim !== undefined) {
      setFailure(null);
      void folderClaimWords(folder.api, claim).then(folder.refuse);
      return;
    }
    const torrents = torrentRows(error);
    if (torrents !== undefined) {
      setFailure(null);
      torrents.forEach(list.markUnavailable);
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
    const pathRow = refusal.path === undefined ? undefined : list.row(refusal.path.input);
    if (pathRow !== undefined) {
      paths.refuse(pathRow);
    }
  };
}

export function createAddForm(api: EngineApi, initial: string, findJob: FindJob, pluginsFor?: PluginsFor) {
  const list = createEntries(api, initial, findJob);
  const selection = createSelection(list);
  const shown = selection.selected;
  const plugins = pluginsFor?.({ rows: list, shown, reprobe: list.retry }) ?? NO_PLUGINS;
  const field = createFolderField(() => list.forgetOverwrites());
  const [failure, setFailure] = createSignal<string | null>(null);
  const [isSubmitting, setSubmitting] = createSignal(false);
  const paths = createPathRefusals(field.folder);
  const isBlocked = (entry: Entry) => blocksAdding(entry) || paths.isRefused(entry) || plugins.blocker(entry) !== undefined;
  const contribution = (entry: Entry) => ({ toAdd: toAdd([entry]).length, blocked: isBlocked(entry) ? 1 : 0, pathRefused: paths.isRefused(entry) ? 1 : 0, ...sizeShare(entry) });
  const tally = createTally(list, contribution);
  const isReady = () => tally.amount("toAdd") > 0 && tally.amount("blocked") === 0 && !plugins.blocksShared();
  const canSubmit = () => isReady() && field.isFolderValid() && field.folderRefusal() === undefined && !isSubmitting();
  const refuse = refuser({ plugins, paths, folder: { api, refuse: field.refuseFolder } }, list, setFailure);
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
  /** The next row after `after` that keeps Download disabled. */
  const nextBlocked = (after: string | undefined) => nextWhere(list, after, isBlocked);
  return { ...list, ...selection, ...field, failure, canSubmit, send, plugins, paths, tally, nextBlocked, count: () => list.order().length };
}

export type AddForm = ReturnType<typeof createAddForm>;
