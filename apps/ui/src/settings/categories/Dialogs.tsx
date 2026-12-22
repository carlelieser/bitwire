// The two questions the section asks: before a category is removed, and
// before the built-in ones are restored (FEATURES §5 "Confirmations").

import { createSignal } from "solid-js";

import { ConfirmDialog } from "../../components";
import { downloads } from "../actions";
import type { CategoryEditor } from "./editor";
import { restoreBlock } from "./restore";
import type { Removing } from "./sectionState";

export function removalBody(target: Removing): string {
  if (target.count === 0) {
    return "No downloads are in it.";
  }
  const rule = target.count === 1 ? "its name gives it" : "their names give them";
  const many = target.isMore ? `More than ${downloads(target.count)}` : downloads(target.count);
  return `${many} in it will go to the category ${rule}.`;
}

export function RemoveDialog(props: { target: Removing; editor: CategoryEditor; onClose: () => void }) {
  const [isBusy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<string>();
  const remove = async () => {
    setBusy(true);
    const refusal = await props.editor.remove(props.target.item);
    setBusy(false);
    setProblem(refusal);
    if (refusal === undefined) {
      props.onClose();
    }
  };
  return (
    <ConfirmDialog
      title={`Remove ${props.target.item.name}?`}
      body={removalBody(props.target)}
      keep="Keep"
      confirm="Remove"
      isHeld={true}
      isBusy={isBusy()}
      problem={problem()}
      onClose={props.onClose}
      onConfirm={() => void remove()}
    />
  );
}

export function RestoreDialog(props: { editor: CategoryEditor; fixedBy: string | undefined; onClose: () => void }) {
  const [isBusy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<string>();
  const block = () => restoreBlock(props.editor.items().filter((item) => !item.isBuiltin), props.fixedBy);
  const restore = async () => {
    setBusy(true);
    const refusal = await props.editor.restoreBuiltin();
    setBusy(false);
    setProblem(refusal);
    if (refusal === undefined) {
      props.onClose();
    }
  };
  return (
    <ConfirmDialog
      title="Restore the built-in categories?"
      body={block() ?? "Their names, extensions, and folders go back to Bitwire's. Your own categories stay."}
      keep="Keep"
      confirm="Restore"
      isHeld={true}
      isBusy={isBusy()}
      isConfirmOff={block() !== undefined}
      problem={problem()}
      onClose={props.onClose}
      onConfirm={() => void restore()}
    />
  );
}
