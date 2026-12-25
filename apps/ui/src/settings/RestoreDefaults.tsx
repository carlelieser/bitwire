// **Restore defaults**, which ends each section.

import { createSignal, Show } from "solid-js";

import { Button, ConfirmDialog } from "../components";
import { message } from "../i18n";
import { restore, type Stores } from "./actions";
import type { Section } from "./catalog";
import { sectionRestoreBlock } from "./categories/restore";

export function RestoreDefaults(props: Stores & { section: Section }) {
  const [isAsking, setAsking] = createSignal(false);
  const block = () => (props.section.id === "categories" ? sectionRestoreBlock(props.engine.view(), props.engine.fixedBy("categories.user")) : undefined);
  const isEnabled = () => props.section.id === "appearance" || props.engine.isReady();
  return (
    <div class="settings-restore">
      <Button disabled={!isEnabled()} onClick={() => setAsking(true)}>
        Restore defaults
      </Button>
      <Show when={isAsking()}>
        <ConfirmDialog
          title={`Restore defaults for ${props.section.label}?`}
          body={block() ?? "Your changes in this section will be lost."}
          isConfirmOff={block() !== undefined}
          keep="Keep"
          confirm="Restore"
          busy={message("settings-restoring")}
          unknownText={message("settings-restore-unknown", { section: props.section.label })}
          isHeld={true}
          isFocusReturned={true}
          onClose={() => setAsking(false)}
          onConfirm={() => restore(props, props.section.id)}
        />
      </Show>
    </div>
  );
}
