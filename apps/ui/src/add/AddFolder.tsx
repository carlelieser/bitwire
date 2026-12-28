import type { Accessor } from "solid-js";

import type { LiveCategories } from "../categories/list";
import { keptAtAdd } from "../category/kept";
import { Button, FieldMessage } from "../components";
import type { FsFreeSpaceParams, QueueView } from "../engine/rpc.gen";
import { type Words, message } from "../i18n";
import type { AddForm } from "./form";
import { type NameState, previewOf } from "./namePreview";
import { pathTooLongReason } from "./pathRefusal";
import { folderSource } from "./queues";
import type { SortedFolders } from "./sorted";

export interface FolderContext {
  queue: QueueView | undefined;
  categories: LiveCategories;
  sorted: SortedFolders | undefined;
}

/** Only while no folder is typed and the queue is known to have none. */
function sortedFor(form: AddForm, { queue, sorted }: FolderContext): SortedFolders | undefined {
  const isOpen = form.folder().trim() === "" && queue !== undefined && queue.directory === undefined;
  return isOpen ? sorted : undefined;
}

export function spaceQuestion(form: AddForm, context: FolderContext): FsFreeSpaceParams | undefined {
  if (!form.isFolderValid()) {
    return undefined;
  }
  const { queue } = context;
  const only = sortedFor(form, context)?.folders;
  const directory = form.folder().trim() || (only?.length === 1 ? only[0] : undefined) || "";
  return { ...(directory === "" ? {} : { directory }), ...(queue === undefined ? {} : { queue: queue.id }) };
}

interface Kept {
  text: Words;
  folder: string;
}

export function keptSource(form: AddForm, names: NameState, categories: LiveCategories): Kept | undefined {
  const entry = form.selected();
  const kept = entry === undefined ? undefined : previewOf(names, entry.input)?.folderKept;
  const folder = form.folder().trim() || categories.downloadFolder;
  return kept === undefined ? undefined : { text: keptAtAdd(kept.category, categories.items, folder), folder };
}

function folderMessage(form: AddForm, context: FolderContext, kept: Kept | undefined): { severity: "info" | "danger"; text: Words } {
  const failure = form.folderFailure();
  if (!form.isFolderValid()) {
    return { severity: "danger", text: message("add-folder-not-full") };
  }
  if (failure !== undefined) {
    return { severity: "danger", text: failure };
  }
  const refusal = form.folderRefusal();
  if (refusal !== undefined) {
    return { severity: "danger", text: refusal };
  }
  if (form.tally.amount("pathRefused") > 0) {
    return { severity: "danger", text: pathTooLongReason() };
  }
  return { severity: "info", text: kept?.text ?? folderSource(form.folder(), context.queue, sortedFor(form, context)) };
}

/** The folder the field would use when empty, so the dialog shows where the files go. */
function folderPlaceholder(form: AddForm, context: FolderContext): string {
  const { queue, categories } = context;
  if (queue?.directory !== undefined) {
    return queue.directory;
  }
  const sorted = sortedFor(form, context);
  if (sorted !== undefined) {
    return sorted.folders.length === 1 ? (sorted.folders[0] ?? "") : message("add-folder-each-category");
  }
  return categories.isLoaded ? categories.downloadFolder : "";
}

export function FolderField(props: { form: AddForm; context: Accessor<FolderContext>; kept: () => Kept | undefined; onChoose: () => void }) {
  const fieldMessage = () => folderMessage(props.form, props.context(), props.kept());
  const isValid = () => props.form.isFolderValid() && props.form.tally.amount("pathRefused") === 0;
  return (
    <div class="bw-field">
      <label for="add-folder">{message("add-folder-label")}</label>
      <div class="add-folder">
        <input
          id="add-folder"
          class="bw-input"
          spellcheck={false}
          placeholder={props.kept()?.folder ?? folderPlaceholder(props.form, props.context())}
          value={props.form.folder()}
          aria-invalid={!isValid()}
          aria-describedby="add-folder-message"
          onInput={(event) => props.form.setFolder(event.currentTarget.value)}
        />
        <Button onClick={() => props.onChoose()}>{message("add-choose")}</Button>
      </div>
      <FieldMessage id="add-folder-message" severity={fieldMessage().severity} text={fieldMessage().text} />
    </div>
  );
}
