// The add dialog's folder: typed, or picked.

import { createSignal } from "solid-js";

import { reasonOf } from "../engine/errors";
import { message, type Words } from "../i18n";
import type { FolderPicker } from "../shell";
import { isAbsoluteFolder } from "./model";

/** `onMoved` runs when the folder changes to another one. */
export function createFolderField(onMoved: () => void) {
  const [folder, writeFolder] = createSignal("");
  const [folderFailure, setFolderFailure] = createSignal<string | undefined>(undefined);
  /** The engine's refusal of the folder, which stands until the folder changes (P-36). */
  const [folderRefusal, refuseFolder] = createSignal<Words | undefined>(undefined);
  const moveTo = (next: string) => {
    if (next !== folder()) {
      onMoved();
      refuseFolder(undefined);
    }
    writeFolder(next);
  };
  const isFolderValid = () => folder().trim() === "" || isAbsoluteFolder(folder());
  /** Typing in the field replaces the folder, so an earlier picker failure no longer applies. */
  const setFolder = (next: string) => {
    setFolderFailure(undefined);
    moveTo(next);
  };
  /** A cancelled pick leaves the folder as it was; a failed pick, or one whose path isn't valid text, is shown under the folder field and leaves it too (P-146). */
  const chooseFolder = async (pick: FolderPicker): Promise<void> => {
    setFolderFailure(undefined);
    try {
      const picked = await pick(folder());
      if (picked?.kind === "chosen") {
        moveTo(picked.path);
      } else if (picked?.kind === "not_unicode") {
        setFolderFailure(message("add-folder-not-unicode"));
      }
    } catch (error: unknown) {
      setFolderFailure(`Bitwire couldn't open the folder picker: ${reasonOf(error)}`);
    }
  };
  return { folder, setFolder, folderFailure, folderRefusal, refuseFolder, isFolderValid, chooseFolder };
}
