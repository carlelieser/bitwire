// **Restore defaults**, which ends each section.

import { createSignal, Show } from "solid-js";

import { Button, ConfirmDialog, FieldMessage } from "../components";
import { unknownOutcome } from "../engine/errors";
import { restore, type Stores } from "./actions";
import type { Section } from "./catalog";
import { sectionRestoreBlock } from "./categories/restore";

export function RestoreDefaults(props: Stores & { section: Section }) {
  const [isAsking, setAsking] = createSignal(false);
  const [problem, setProblem] = createSignal<string>();
  const block = () => (props.section.id === "categories" ? sectionRestoreBlock(props.engine.view(), props.engine.fixedBy("categories.user")) : undefined);
  const isEnabled = () => props.section.id === "appearance" || props.engine.isReady();
  return (
    <div class="settings-restore">
      <Button disabled={!isEnabled()} onClick={() => setAsking(true)}>
        Restore defaults
      </Button>
      <Show when={problem()}>{(text) => (text() === unknownOutcome() ? <FieldMessage id="restore-message" severity="warning" text={text()} /> : <p role="alert">{text()}</p>)}</Show>
      <Show when={isAsking()}>
        <ConfirmDialog
          title={`Restore defaults for ${props.section.label}?`}
          body={block() ?? "Your changes in this section will be lost."}
          isConfirmOff={block() !== undefined}
          keep="Keep"
          confirm="Restore"
          onClose={() => setAsking(false)}
          onConfirm={() => void restore(props, props.section.id).then(setProblem)}
        />
      </Show>
    </div>
  );
}
