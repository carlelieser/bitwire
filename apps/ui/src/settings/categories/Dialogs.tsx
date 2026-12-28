import { ConfirmDialog } from "../../components";
import { message } from "../../i18n";
import { downloads } from "../actions";
import type { CategoryEditor } from "./editor";
import { restoreBlock } from "./restore";
import type { Removing } from "./sectionState";

/** Mirrors what the engine does to a removed category's downloads: each takes the category the rules give it, and saved files stay where they are. */
const FORGOTTEN_MANY = message("settings-categories-forgotten-many");
const FORGOTTEN_ONE = message("settings-categories-forgotten-one");

export function removalBody(target: Removing): string {
  if (target.count === 0) {
    return message("settings-categories-no-downloads");
  }
  const isOne = target.count === 1;
  const many = target.isMore ? message("settings-categories-more-than", { downloads: downloads(target.count) }) : downloads(target.count);
  return message(isOne ? "settings-categories-removal-body-one" : "settings-categories-removal-body-many", { many, forgotten: isOne ? FORGOTTEN_ONE : FORGOTTEN_MANY });
}

/** While the engine is asked, Esc and Keep do nothing: closing would not stop the change, and a late refusal would be shown nowhere. */
export function RemoveDialog(props: { target: Removing; editor: CategoryEditor; onClose: () => void }) {
  return (
    <ConfirmDialog
      title={message("settings-categories-remove-title", { name: props.target.item.name })}
      body={removalBody(props.target)}
      keep={message("settings-keep")}
      confirm={message("settings-categories-remove-confirm")}
      busy={message("settings-removing")}
      isHeld={true}
      onClose={props.onClose}
      onConfirm={() => props.editor.remove(props.target.item)}
    />
  );
}

export function RestoreDialog(props: { editor: CategoryEditor; fixedBy: string | undefined; onClose: () => void }) {
  const block = () => restoreBlock(props.editor.items().filter((item) => !item.isBuiltin), props.fixedBy);
  return (
    <ConfirmDialog
      title={message("settings-categories-restore-title")}
      body={block() ?? message("settings-categories-restore-body")}
      keep={message("settings-keep")}
      confirm={message("settings-categories-restore-confirm")}
      busy={message("settings-restoring")}
      isHeld={true}
      isConfirmOff={block() !== undefined}
      onClose={props.onClose}
      onConfirm={() => props.editor.restoreBuiltin()}
    />
  );
}
