import { createSignal, For, onCleanup } from "solid-js";

import { Toast } from "./Toast";
import type { ToastQueue } from "./toasts";

import "./toast.css";

/** Bottom-center of the main window; mount once (FEATURES §5.1). */
export function ToastHost(props: { queue: ToastQueue }) {
  const [items, setItems] = createSignal(props.queue.items);
  onCleanup(props.queue.subscribe(() => setItems(props.queue.items)));
  return (
    <div class="bw-toast-host">
      <For each={items()}>
        {(toast) => (
          <Toast
            message={toast.message}
            action={toast.action}
            onHold={(reason) => props.queue.hold(toast.id, reason)}
            onRelease={(reason) => props.queue.release(toast.id, reason)}
            onDone={() => props.queue.dismiss(toast.id)}
          />
        )}
      </For>
    </div>
  );
}
