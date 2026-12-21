// **Restore defaults**, which ends each section.

import { createSignal, Show } from "solid-js";

import { Button, ConfirmDialog } from "../components";
import { restore } from "./actions";
import type { Section } from "./catalog";
import type { SectionsProps } from "./SectionContent";

export function RestoreDefaults(props: SectionsProps & { section: Section }) {
  const [isAsking, setAsking] = createSignal(false);
  const [problem, setProblem] = createSignal<string>();
  const isEnabled = () => props.section.id === "appearance" || props.engine.isReady();
  return (
    <div class="settings-restore">
      <Button disabled={!isEnabled()} onClick={() => setAsking(true)}>
        Restore defaults
      </Button>
      <Show when={problem()}>{(text) => <p role="alert">{text()}</p>}</Show>
      <Show when={isAsking()}>
        <ConfirmDialog
          title={`Restore defaults for ${props.section.label}?`}
          body="Your changes in this section will be lost."
          keep="Keep"
          confirm="Restore"
          onClose={() => setAsking(false)}
          onConfirm={() => void restore(props, props.section.id).then(setProblem)}
        />
      </Show>
    </div>
  );
}
