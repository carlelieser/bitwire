// The add dialog's folder: typed, or picked.

import { createSignal } from "solid-js";

import { reasonOf } from "../engine/errors";
import type { Words } from "../i18n";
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
  /** A cancelled pick leaves the folder as it was; a failed pick is shown under the folder field. */
  const chooseFolder = async (pick: (current: string) => Promise<string | null>): Promise<void> => {
    setFolderFailure(undefined);
    try {
      const picked = await pick(folder());
      if (picked !== null) {
        moveTo(picked);
      }
    } catch (error: unknown) {
      setFolderFailure(`Bitwire couldn't open the folder picker: ${reasonOf(error)}`);
    }
  };
  return { folder, setFolder, folderFailure, folderRefusal, refuseFolder, isFolderValid, chooseFolder };
}
