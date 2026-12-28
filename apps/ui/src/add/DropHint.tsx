import { Show } from "solid-js";

import { message } from "../i18n";

export function DropHint(props: { isOver: () => boolean }) {
  return (
    <Show when={props.isOver()}>
      <div class="drop-hint" aria-hidden="true">
        <span>{message("add-drop-hint")}</span>
      </div>
    </Show>
  );
}
