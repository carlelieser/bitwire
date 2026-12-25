// Notices at the top of a section of Settings.

import { createResource, For, Show } from "solid-js";

import { InlineAlert } from "../components";
import type { Shell } from "../shell";
import type { SectionId } from "./catalog";
import type { EngineSettingsStore } from "./engine";
import { createLeftOver, leftOverText } from "./leftOver";
import { startAlerts } from "./pairs";

/** What the engine's start left out of the settings that this section shows (P-159): saved settings that don't fit together, or a built-in category set aside, until a change makes them fit. */
export function StartWarnings(props: { engine: EngineSettingsStore; section: SectionId }) {
  return <For each={startAlerts(props.engine.view()?.startWarnings, props.section)}>{(text) => <InlineAlert severity="warning">{text}</InlineAlert>}</For>;
}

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

