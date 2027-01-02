import { Show } from "solid-js";

import { Button, Prose } from "../components";
import { withoutStop } from "../engine/errors";
import { message, sentence } from "../i18n";
import type { Shell } from "../shell";
import { createUpdates } from "./status";
import type { UpdateStatus } from "./status";

/** In the status bar, once an update is ready: it can wait, so it interrupts nothing. */
export function UpdateNotice(props: { shell: Shell }) {
  const updates = createUpdates(props.shell);
  const ready = () => {
    const status = updates.status();
    return status.kind === "ready" ? status : undefined;
  };
  return (
    <Show when={ready()} fallback={<Show when={updates.refusal()}>{(cause) => <span class="update-notice" role="alert"><Prose text={sentence("update-not-ready", { cause: withoutStop(cause()) })} /></span>}</Show>}>
      {(status) => (
        <span class="update-notice" role="status">
          <span><Prose text={sentence("update-ready-notice", { version: status().version })} /></span>
          <Show when={preview(status().notes)}>{(text) => <span>{text()}</span>}</Show>
          <Button onClick={() => void updates.install()}>{message("update-restart-to-update")}</Button>
          <Button onClick={() => void props.shell.openWebLink(status().releaseUrl)}>{message("update-full-release-notes")}</Button>
        </span>
      )}
    </Show>
  );
}

/** The first 12 lines of the notes, as plain text; nothing when there are none. */
function preview(notes: string | null): string | undefined {
  if (!notes) return undefined;
  const text = notes.split(/\r?\n/).slice(0, 12).join(" ").trim();
  return text || undefined;
}

export type ReadyStatus = Extract<UpdateStatus, { kind: "ready" }>;
