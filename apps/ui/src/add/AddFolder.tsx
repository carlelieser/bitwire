// The add dialog's Folder field and the folder its free space is asked of.

import { Button, FieldMessage } from "../components";
import type { FsFreeSpaceParams, QueueView } from "../engine/rpc.gen";
import type { AddForm } from "./form";
import { folderSource } from "./queues";

/** The folder the engine should measure; none while the typed folder is not a full path. */
export function spaceQuestion(form: AddForm, queue: QueueView | undefined): FsFreeSpaceParams | undefined {
  if (!form.isFolderValid()) {
    return undefined;
  }
  const directory = form.folder().trim();
  return { ...(directory === "" ? {} : { directory }), ...(queue === undefined ? {} : { queue: queue.id }) };
}

/** What the folder field says: an invalid path first, then a picker failure, then the source of the folder. */
function folderMessage(form: AddForm, queue: QueueView | undefined): { severity: "info" | "danger"; text: string } {
  const failure = form.folderFailure();
  if (!form.isFolderValid()) {
    return { severity: "danger", text: "Enter a full folder path." };
  }
  if (failure !== undefined) {
    return { severity: "danger", text: failure };
  }
  return { severity: "info", text: folderSource(form.folder(), queue) };
}

export function FolderField(props: { form: AddForm; queue: QueueView | undefined; onChoose: () => void }) {
  const isValid = () => props.form.isFolderValid();
  const message = () => folderMessage(props.form, props.queue);
  return (
    <div class="bw-field">
      <label for="add-folder">Folder</label>
      <div class="add-folder">
        <input
          id="add-folder"
          class="bw-input"
          spellcheck={false}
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
