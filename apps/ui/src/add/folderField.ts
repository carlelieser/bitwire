// The add dialog's folder: typed, or picked.

import { createSignal } from "solid-js";

import { reasonOf } from "../engine/errors";
import { isAbsoluteFolder } from "./model";

export function createFolderField() {
  const [folder, writeFolder] = createSignal("");
  const [folderFailure, setFolderFailure] = createSignal<string | undefined>(undefined);
  const isFolderValid = () => folder().trim() === "" || isAbsoluteFolder(folder());
  /** Typing in the field replaces the folder, so an earlier picker failure no longer applies. */
  const setFolder = (next: string) => {
    setFolderFailure(undefined);
    writeFolder(next);
  };
  /** A cancelled pick leaves the folder as it was; a failed pick is shown under the folder field. */
  const chooseFolder = async (pick: (current: string) => Promise<string | null>): Promise<void> => {
    setFolderFailure(undefined);
    try {
      const picked = await pick(folder());
      if (picked !== null) {
        writeFolder(picked);
      }
    } catch (error: unknown) {
      setFolderFailure(`Bitwire couldn't open the folder picker: ${reasonOf(error)}`);
    }
  };
  return { folder, setFolder, folderFailure, isFolderValid, chooseFolder };
}
