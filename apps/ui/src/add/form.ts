// The add dialog's live state: what was typed, each entry's probe, the folder.

import { createSignal } from "solid-js";

import { CATEGORY_REFUSED } from "../category/refusal";
import type { EngineApi } from "../engine/rpc.gen";
import type { Words } from "../i18n";
import { BROWSER_SCHEDULER, type Scheduler } from "../engine/scheduler";
import type { DuplicateTransport } from "./duplicates";
import { addRefusal } from "./addRefusal";
import { folderWords } from "../settings/folderRefusal";
import { folderClaimOf, folderClaimWords } from "./folderClaim";
import { folderNotUnicodeText } from "./folderNotUnicode";
import { createEntries, createSelection } from "./entries";
import { createFolderField } from "./folderField";
import { blocksAdding, type Entry, canBeDownloaded, toAdd } from "./model";
import { createPathRefusals, type PathRefusals } from "./pathRefusal";
import { nextWhere, type RowReader } from "./rows";
import { sizeShare } from "./space";
import { createTally } from "./tally";
import { type AddPlugins, NO_PLUGINS } from "./pluginForms";
import { callShare, isSplit as isCallSplit } from "./callSize";
import type { Batch } from "./pluginRows";
import { type Added, AddFailure, DEFAULT_LIMITS, type Limits, submit } from "./submit";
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
  refuse: (text: Words) => void;
}

/** Puts a refused add where it belongs: under a plugin's field, under a row's own field, or in the dialog's alert. */
function refuser({ plugins, paths, folder }: { plugins: AddPlugins; paths: PathRefusals; folder: FolderRefuser }, list: ReturnType<typeof createEntries>, setFailure: (message: Words | null, isUnknown?: boolean) => void) {
  return (error: unknown) => {
    if (plugins.refuse(error)) {
      setFailure(null);
      return;
    }
    const refused = error instanceof AddFailure ? error.cause : error;
    const claim = folderClaimOf(refused);
    if (claim !== undefined) {
      setFailure(null);
      void folderClaimWords(folder.api, claim).then(folder.refuse);
      return;
    }
    const unreadable = folderNotUnicodeText(error);
    if (unreadable !== undefined) {
      setFailure(null);
      folder.refuse(unreadable);
      return;
    }
    const refusedFolder = folderWords(refused);
    if (refusedFolder !== undefined) {
      setFailure(null);
      folder.refuse(refusedFolder);
      return;
    }
    const torrents = torrentRows(error);
    if (torrents !== undefined) {
      setFailure(null);
      torrents.forEach(list.markUnavailable);
      return;
    }
    const refusal = addRefusal(error);
    setFailure(refusal.unknownOutcome ?? refusal.alert ?? null, refusal.unknownOutcome !== undefined);
    if (refusal.row !== undefined) {
      list.refuse(refusal.row.input, refusal.row.refusals);
    }
    if (refusal.category !== undefined) {
      list.refuseCategory(refusal.category.input, CATEGORY_REFUSED);
    }
    if (refusal.tooLarge !== undefined) {
      list.refuseSize(refusal.tooLarge.input, refusal.tooLarge.text);
    }
    const pathRow = refusal.path === undefined ? undefined : list.row(refusal.path.input);
    if (pathRow !== undefined) {
      paths.refuse(pathRow);
    }
  };
}

/** What the add form is made with besides its engine and text; `limits` are for tests. */
export interface AddFormOptions {
  pluginsFor?: PluginsFor | undefined;
  /** Tells of the engine's return, which runs the duplicate check at once. */
  transport?: DuplicateTransport | undefined;
  /** When the duplicate check is asked again; the browser's unless a test moves it. */
  scheduler?: Scheduler | undefined;
  limits?: Limits | undefined;
}

/** Why there is nothing to add: every checked row is a skipped duplicate, no row is there, none can be checked, or none is checked. */
export type NothingToAdd = "skipped" | "empty" | "unavailable" | "unchecked";

/** What sending the rows works with. */
interface Sender {
  list: ReturnType<typeof createEntries>;
  plugins: AddPlugins;
  paths: PathRefusals;
  folder: () => string;
  /** Puts the engine's refusal of the folder under the Folder field. */
  refuseFolder: (text: Words) => void;
  limits: Limits;
  setFailure: (message: Words | null, isUnknown?: boolean) => void;
  setSubmitting: (isSubmitting: boolean) => void;
}

/**
 * Download and Add paused: the added jobs, or nothing when the add stopped.
 * A failed call puts its refusal where it belongs, and the rows of the
 * calls added before it leave, so Download again sends none of them twice.
 */
function createSend(api: EngineApi, deps: Sender) {
  const { list, plugins, limits, setFailure } = deps;
  const refuse = refuser({ plugins, paths: deps.paths, folder: { api, refuse: deps.refuseFolder } }, list, setFailure);
  const failed = (error: unknown) => {
    if (error instanceof AddFailure) {
      list.duplicates.own(error.ids);
      list.drop(error.sent.map((entry) => entry.input));
    }
    refuse(error);
  };
  return async (isPaused: boolean, chosenQueue: () => Promise<string | undefined>): Promise<Added | undefined> => {
    deps.setSubmitting(true);
    try {
      if (!(await plugins.prepare(toAdd(list.entries())))) {
        return undefined;
      }
      const submission = { entries: list.entries(), folder: deps.folder(), isPaused, pluginFields: plugins.fieldsOf, callFields: plugins.callFields, limits };
      list.duplicates.pause();
      const added = await submit(api, { ...submission, queue: await chosenQueue() });
      list.duplicates.own(added.ids);
      setFailure(null);
      list.scrub();
      return added;
    } catch (error: unknown) {
      failed(error);
      list.duplicates.resume();
      return undefined;
    } finally {
      deps.setSubmitting(false);
    }
  };
}

export function createAddForm(api: EngineApi, initial: string, options: AddFormOptions = {}) {
  const { pluginsFor } = options;
  const list = createEntries(api, initial, { scheduler: options.scheduler ?? BROWSER_SCHEDULER, transport: options.transport });
  const selection = createSelection(list);
  const plugins = pluginsFor?.({ rows: list, shown: selection.selected, reprobe: list.retry }) ?? NO_PLUGINS;
  const field = createFolderField(() => list.forgetOverwrites());
  const [failure, setAlert] = createSignal<Words | null>(null);
  const [unknownOutcome, setUnknownOutcome] = createSignal<Words | null>(null);
  /** The alert's text: a failure, or an add the engine may or may not have made (P-122), shown as a warning. */
  const setFailure = (message: Words | null, isUnknown = false) => (setAlert(isUnknown ? null : message), setUnknownOutcome(isUnknown ? message : null));
  const [isSubmitting, setSubmitting] = createSignal(false);
  const paths = createPathRefusals(field.folder);
  const isBlocked = (entry: Entry) => blocksAdding(entry) || paths.isRefused(entry) || plugins.blocker(entry) !== undefined;
  const contribution = (entry: Entry) => ({ rows: 1, downloadable: canBeDownloaded(entry) ? 1 : 0, checked: entry.isChecked ? 1 : 0, toAdd: toAdd([entry]).length, blocked: isBlocked(entry) ? 1 : 0, pathRefused: paths.isRefused(entry) ? 1 : 0, ...sizeShare(entry) });
  const tally = createTally(list, contribution);
  const limits = options.limits ?? DEFAULT_LIMITS;
  // Only plugins' batch steps care how many calls a Download makes, so without plugins no row's bytes are counted.
  const calls = pluginsFor === undefined ? undefined : createTally(list, (entry) => callShare(entry, plugins.fieldsOf));
  const isSplit = (batch: Batch) => calls !== undefined && isCallSplit(calls, batch, limits);
  /** Why Download has nothing to add, by what the person can do next; one rule for the line and for Download. */
  const nothingToAdd = (): NothingToAdd | undefined => {
    if (tally.amount("toAdd") > 0) {
      return undefined;
    }
    if (tally.amount("checked") > 0) {
      return "skipped";
    }
    if (tally.amount("rows") === 0) {
      return "empty";
    }
    return tally.amount("downloadable") === 0 ? "unavailable" : "unchecked";
  };
  const isReady = () => nothingToAdd() === undefined && tally.amount("blocked") === 0 && !plugins.blocksShared();
  const canSubmit = () => isReady() && field.isFolderValid() && field.folderRefusal() === undefined && !isSubmitting();
  const send = createSend(api, { list, plugins, paths, folder: field.folder, refuseFolder: field.refuseFolder, limits, setFailure, setSubmitting });
  /** The next row after `after` that keeps Download disabled. */
  const nextBlocked = (after: string | undefined) => nextWhere(list, after, isBlocked);
  return { ...list, ...selection, ...field, failure, unknownOutcome, canSubmit, nothingToAdd, send, plugins, paths, tally, isSplit, nextBlocked, count: () => list.order().length };
}

export type AddForm = ReturnType<typeof createAddForm>;
