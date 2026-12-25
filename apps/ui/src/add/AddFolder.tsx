// The add dialog's Folder field and the folder its free space is asked of.

import type { Accessor } from "solid-js";

import type { LiveCategories } from "../categories/list";
import { keptAtAdd } from "../category/kept";
import { Button, FieldMessage } from "../components";
import type { FsFreeSpaceParams, QueueView } from "../engine/rpc.gen";
import type { Words } from "../i18n";
import type { AddForm } from "./form";
import { type NameState, previewOf } from "./namePreview";
import { PATH_TOO_LONG_REASON } from "./pathRefusal";
import { folderSource } from "./queues";
import type { SortedFolders } from "./sorted";

/** What decides the folder besides the form: the queue, the category settings, and the folders of the checked rows' categories. */
export interface FolderContext {
  queue: QueueView | undefined;
  categories: LiveCategories;
  sorted: SortedFolders | undefined;
}

/** The category folders the checked rows go to: only while no folder is typed and the queue is known to have none (it is not, while the queues are unread or failed to load). */
function sortedFor(form: AddForm, { queue, sorted }: FolderContext): SortedFolders | undefined {
  const isOpen = form.folder().trim() === "" && queue !== undefined && queue.directory === undefined;
  return isOpen ? sorted : undefined;
}

/** The folder the engine should measure: the typed one, else the one category sorting gives every checked row; none while the typed folder is not a full path. */
export function spaceQuestion(form: AddForm, context: FolderContext): FsFreeSpaceParams | undefined {
  if (!form.isFolderValid()) {
    return undefined;
  }
  const { queue } = context;
  const only = sortedFor(form, context)?.folders;
  const directory = form.folder().trim() || (only?.length === 1 ? only[0] : undefined) || "";
  return { ...(directory === "" ? {} : { directory }), ...(queue === undefined ? {} : { queue: queue.id }) };
}

/** Where a row whose category's folder is too long saves instead, and what the field says of it. */
interface Kept {
  text: string;
  folder: string;
}

/** What the folder field says of the row shown whose category's folder is too long: where it saves instead, the folder given else the download folder (P-40). */
export function keptSource(form: AddForm, names: NameState, categories: LiveCategories): Kept | undefined {
  const entry = form.selected();
  const kept = entry === undefined ? undefined : previewOf(names, entry.input)?.folderKept;
  const folder = form.folder().trim() || categories.downloadFolder;
  return kept === undefined ? undefined : { text: keptAtAdd(kept.category, categories.items, folder), folder };
}

/** What the folder field says: an invalid path first, then a picker failure, then a row's path too long, then the source of the folder. */
function folderMessage(form: AddForm, context: FolderContext, kept: Kept | undefined): { severity: "info" | "danger"; text: Words } {
  const failure = form.folderFailure();
  if (!form.isFolderValid()) {
    return { severity: "danger", text: "Enter a full folder path." };
  }
  if (failure !== undefined) {
    return { severity: "danger", text: failure };
  }
  const refusal = form.folderRefusal();
  if (refusal !== undefined) {
    return { severity: "danger", text: refusal };
  }
  if (form.tally.amount("pathRefused") > 0) {
    return { severity: "danger", text: PATH_TOO_LONG_REASON };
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
    return sorted.folders.length === 1 ? (sorted.folders[0] ?? "") : "Each file's category folder";
  }
  return categories.isLoaded ? categories.downloadFolder : "";
}

export function FolderField(props: { form: AddForm; context: Accessor<FolderContext>; kept: () => Kept | undefined; onChoose: () => void }) {
  const message = () => folderMessage(props.form, props.context(), props.kept());
  const isValid = () => props.form.isFolderValid() && props.form.tally.amount("pathRefused") === 0;
  return (
    <div class="bw-field">
      <label for="add-folder">Folder</label>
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
        <Button onClick={() => props.onChoose()}>Choose…</Button>
      </div>
      <FieldMessage id="add-folder-message" severity={message().severity} text={message().text} />
    </div>
  );
}
