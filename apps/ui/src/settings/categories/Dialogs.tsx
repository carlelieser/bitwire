// The two questions the section asks: before a category is removed, and
// before the built-in ones are restored (FEATURES §5 "Confirmations").

import { ConfirmDialog } from "../../components";
import { downloads } from "../actions";
import type { CategoryEditor } from "./editor";
import type { Removing } from "./sectionState";

export function removalBody(target: Removing): string {
  if (target.count === 0) {
    return "No downloads are in it.";
  }
  const rule = target.count === 1 ? "its name gives it" : "their names give them";
  return `${downloads(target.count)} in it will go to the category ${rule}.`;
}

export function RemoveDialog(props: { target: Removing; editor: CategoryEditor; onClose: () => void }) {
  return <ConfirmDialog title={`Remove ${props.target.item.name}?`} body={removalBody(props.target)} keep="Keep" confirm="Remove" onClose={props.onClose} onConfirm={() => void props.editor.remove(props.target.item.id)} />;
}

export function RestoreDialog(props: { editor: CategoryEditor; onClose: () => void }) {
  return (
    <ConfirmDialog
      title="Restore the built-in categories?"
      body="Their names, extensions, and folders go back to Bitwire's. Your own categories stay."
      keep="Keep"
      confirm="Restore"
      onClose={props.onClose}
      onConfirm={() => void props.editor.restoreBuiltin()}
    />
  );
}
