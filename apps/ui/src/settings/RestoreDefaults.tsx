// **Restore defaults**, which ends each section.

import { createSignal, Show } from "solid-js";

import { Button, ConfirmDialog, FieldMessage } from "../components";
import { unknownOutcome } from "../engine/errors";
import { message } from "../i18n";
import { restore, type Stores } from "./actions";
import type { Section } from "./catalog";
import { sectionRestoreBlock } from "./categories/restore";

export function RestoreDefaults(props: Stores & { section: Section }) {
  const [isAsking, setAsking] = createSignal(false);
  const [problem, setProblem] = createSignal<string>();
  const block = () => (props.section.id === "categories" ? sectionRestoreBlock(props.engine.view(), props.engine.fixedBy("categories.user")) : undefined);
  const isEnabled = () => props.section.id === "appearance" || props.engine.isReady();
  /** A refusal shows in the question. An outcome nobody knows closes it and is said beside the button, as the question cannot tell what to keep. */
  const settled = (refusal: string | undefined) => {
    const isUnknown = refusal === unknownOutcome();
    setProblem(isUnknown ? refusal : undefined);
    return isUnknown ? undefined : refusal;
  };
  return (
    <div class="settings-restore">
      <Button disabled={!isEnabled()} onClick={() => setAsking(true)}>
        Restore defaults
      </Button>
      <Show when={problem()}>{(text) => <FieldMessage id="restore-message" severity="warning" text={text()} />}</Show>
      <Show when={isAsking()}>
        <ConfirmDialog
          title={`Restore defaults for ${props.section.label}?`}
          body={block() ?? "Your changes in this section will be lost."}
          isConfirmOff={block() !== undefined}
          keep="Keep"
          confirm="Restore"
          busy={message("settings-restoring")}
          isHeld={true}
          isFocusReturned={true}
          onClose={() => setAsking(false)}
          onConfirm={() => restore(props, props.section.id).then(settled)}
        />
      </Show>
    </div>
  );
}
