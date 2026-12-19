import { Show } from "solid-js";

import { Button } from "../components";
import type { Shell } from "../shell";
import { createUpdates } from "./status";

/** In the status bar, once an update is ready: it can wait, so it interrupts nothing. */
export function UpdateNotice(props: { shell: Shell }) {
  const updates = createUpdates(props.shell);
  const version = () => {
    const status = updates.status();
    return status.kind === "ready" ? status.version : undefined;
  };
  return (
    <Show when={version()} fallback={<Show when={updates.refusal()}>{(cause) => <span class="update-notice" role="alert">Bitwire wasn't updated. {cause()}</span>}</Show>}>
      {(ready) => (
        <span class="update-notice" role="status">
          <span>
            Bitwire <span class="numeric">{ready()}</span> is ready.
          </span>
          <Button onClick={() => void updates.install()}>Restart to update</Button>
        </span>
      )}
    </Show>
  );
}
