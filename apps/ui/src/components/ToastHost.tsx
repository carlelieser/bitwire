import { createSignal, For, onCleanup } from "solid-js";

import { Toast } from "./Toast";
import type { ToastQueue } from "./toasts";
import { isUndoKey, UNDO } from "./undoKey";

import "./toast.css";

/** Bottom-center of the main window; mount once (FEATURES §5.1). */
export function ToastHost(props: { queue: ToastQueue }) {
  const [items, setItems] = createSignal(props.queue.items);
  onCleanup(props.queue.subscribe(() => setItems(props.queue.items)));
  const isMac = /mac/i.test(navigator.platform);
  const onKey = (event: KeyboardEvent) => {
    if (isUndoKey(event, isMac) && props.queue.runNewest(UNDO)) {
      event.preventDefault();
    }
  };
  document.addEventListener("keydown", onKey);
  onCleanup(() => document.removeEventListener("keydown", onKey));
  return (
    <div class="bw-toast-host">
      <For each={items()}>
        {(toast) => (
          <Toast
            message={toast.message}
            action={toast.action}
            severity={toast.severity}
            onHold={(reason) => props.queue.hold(toast.id, reason)}
            onRelease={(reason) => props.queue.release(toast.id, reason)}
            onDone={() => props.queue.dismiss(toast.id)}
          />
        )}
      </For>
    </div>
  );
}
