// Notices at the top of the general section.

import { createResource, Show } from "solid-js";

import { InlineAlert } from "../components";
import type { Shell } from "../shell";
import { createLeftOver, leftOverText } from "./leftOver";

/** A `config.toml` in the data folder, which the engine no longer reads. */
export function LeftOverNotice(props: { shell: Shell }) {
  const left = createLeftOver(props.shell, localStorage);
  return (
    <Show when={left.notice()}>
      {(leftOver) => (
        <InlineAlert severity="info" action={{ label: "Dismiss", onClick: left.dismiss }}>
          {leftOverText(leftOver())}
        </InlineAlert>
      )}
    </Show>
  );
}

/** Some Linux desktops have no place for the tray icon. */
export function TrayNotice(props: { shell: Shell }) {
  const [hasTray] = createResource(() => props.shell.hasTray());
  return (
    <Show when={hasTray() === false}>
      <InlineAlert severity="info">Your desktop doesn't show tray icons. Closing the window minimizes Bitwire.</InlineAlert>
    </Show>
  );
}

