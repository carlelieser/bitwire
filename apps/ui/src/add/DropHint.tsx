import { Show } from "solid-js";

export function DropHint(props: { isOver: () => boolean }) {
  return (
    <Show when={props.isOver()}>
      <div class="drop-hint" aria-hidden="true">
        <span>Drop links to add them</span>
      </div>
    </Show>
  );
}
