// A folder field's picker: a chosen folder goes in, and one whose path isn't
// valid text is said under the field, which keeps its folder (#617, P-146).

import { createSignal } from "solid-js";

import { message } from "./i18n";
import type { FolderPicker } from "./shell";

/** `notUnicodeId` is the field's own message for a folder whose path isn't valid text; it stands until the field changes or a folder is chosen. */
export function createFolderPick(notUnicodeId: string) {
  const [problem, setProblem] = createSignal<string>();
  /** Asks `pick`, starting in `current`; a cancelled pick changes nothing. */
  const choose = async (pick: FolderPicker, current: string, onChosen: (path: string) => unknown): Promise<void> => {
    const picked = await pick(current);
    if (picked?.kind === "not_unicode") {
      setProblem(message(notUnicodeId));
    } else if (picked?.kind === "chosen") {
      setProblem(undefined);
      await onChosen(picked.path);
    }
  };
  return { problem, clear: () => setProblem(undefined), choose };
}
