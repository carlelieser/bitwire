import { Show } from "solid-js";

import { Button, Prose } from "../components";
import { withoutStop } from "../engine/errors";
import { message, sentence } from "../i18n";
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
    <Show when={version()} fallback={<Show when={updates.refusal()}>{(cause) => <span class="update-notice" role="alert"><Prose text={sentence("update-not-ready", { cause: withoutStop(cause()) })} /></span>}</Show>}>
      {(ready) => (
        <span class="update-notice" role="status">
          <span><Prose text={sentence("update-ready-notice", { version: ready() })} /></span>
          <Button onClick={() => void updates.install()}>{message("update-restart-to-update")}</Button>
        </span>
      )}
    </Show>
  );
}
