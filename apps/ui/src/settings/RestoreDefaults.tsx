import { createSignal, Show } from "solid-js";

import { Button, ConfirmDialog } from "../components";
import { message, sentence } from "../i18n";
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
        {message("settings-restore-defaults")}
      </Button>
      <Show when={isAsking()}>
        <ConfirmDialog
          title={message("settings-restore-title", { label: props.section.label })}
          body={block() ?? message("settings-restore-body")}
          isConfirmOff={block() !== undefined}
          keep={message("settings-keep")}
          confirm={message("settings-restore-confirm")} 
          busy={message("settings-restoring")}
          unknownText={sentence("settings-restore-unknown", { section: props.section.label })}
          isHeld={true}
          onClose={() => setAsking(false)}
          onConfirm={() => restore(props, props.section.id)}
        />
      </Show>
    </div>
  );
}
