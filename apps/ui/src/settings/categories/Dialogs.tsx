// The two questions the section asks: before a category is removed, and
// before the built-in ones are restored (FEATURES §5 "Confirmations").

import { ConfirmDialog } from "../../components";
import { message } from "../../i18n";
import { downloads } from "../actions";
import type { CategoryEditor } from "./editor";
import { restoreBlock } from "./restore";
import type { Removing } from "./sectionState";

/** What happens to the downloads of a removed category, as the engine does it: each takes the category the rules give it, the category chosen by hand is forgotten, and a file already saved stays where it is (FEATURES F-3.3), while a download not yet started that sorting put in the category's folder goes to its new category's folder. */
const FORGOTTEN_MANY = "A category you chose by hand for them is forgotten. Files already saved stay where they are; those not yet started that sorting put in its folder go to the folder of the category they get.";
const FORGOTTEN_ONE = "A category you chose by hand for it is forgotten. A file already saved stays where it is; if it hasn't started and sorting put it in this folder, it goes to the folder of the category it gets.";

export function removalBody(target: Removing): string {
  if (target.count === 0) {
    return "No downloads are in it.";
  }
  const isOne = target.count === 1;
  const many = target.isMore ? `More than ${downloads(target.count)}` : downloads(target.count);
  return `${many} in it will go to the category ${isOne ? "its name gives it" : "their names give them"}. ${isOne ? FORGOTTEN_ONE : FORGOTTEN_MANY}`;
}

/** The question before a category is removed. While the engine is asked, Esc and Keep do nothing: closing would not stop the change, and a refusal that came back late would be shown nowhere. */
export function RemoveDialog(props: { target: Removing; editor: CategoryEditor; onClose: () => void }) {
  return (
    <ConfirmDialog
      title={`Remove ${props.target.item.name}?`}
      body={removalBody(props.target)}
      keep="Keep"
      confirm="Remove"
      busy={message("settings-removing")}
      isHeld={true}
      onClose={props.onClose}
      onConfirm={() => props.editor.remove(props.target.item)}
    />
  );
}

/** The question before the built-in categories are restored; it holds while the engine is asked as `RemoveDialog` does. */
export function RestoreDialog(props: { editor: CategoryEditor; fixedBy: string | undefined; onClose: () => void }) {
  const block = () => restoreBlock(props.editor.items().filter((item) => !item.isBuiltin), props.fixedBy);
  return (
    <ConfirmDialog
      title="Restore the built-in categories?"
      body={block() ?? "Their names, extensions, and folders go back to Bitwire's. Your own categories stay."}
      keep="Keep"
      confirm="Restore"
      busy={message("settings-restoring")}
      isHeld={true}
      isFocusReturned={true}
      isConfirmOff={block() !== undefined}
      onClose={props.onClose}
      onConfirm={() => props.editor.restoreBuiltin()}
    />
  );
}
