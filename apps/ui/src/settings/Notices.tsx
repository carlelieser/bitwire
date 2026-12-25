// Notices at the top of a section of Settings.

import { createResource, For, Show } from "solid-js";

import { InlineAlert, Prose } from "../components";
import type { Shell } from "../shell";
import type { SectionId } from "./catalog";
import { configNotPrivate, configNotPrivateText } from "./configNotPrivate";
import type { EngineSettingsStore } from "./engine";
import { createLeftOver, leftOverText } from "./leftOver";
import { startAlerts } from "./pairs";

/** What the engine's start left out of the settings that this section shows (P-159): saved settings that don't fit together, or a built-in category set aside, until a change makes them fit. */
export function StartWarnings(props: { engine: EngineSettingsStore; section: SectionId }) {
  return <For each={startAlerts(props.engine.view()?.startWarnings, props.section)}>{(text) => <InlineAlert severity="warning">{text}</InlineAlert>}</For>;
}

/** While the engine reads a settings file others may read and couldn't make private (P-139): no action, no toast, no notification. */
export function ConfigNotPrivateNotice(props: { engine: EngineSettingsStore }) {
  return (
    <Show when={configNotPrivate(props.engine.view())}>
      {(warning) => (
        <InlineAlert severity="warning">
          <Prose text={configNotPrivateText(warning())} />
        </InlineAlert>
      )}
    </Show>
  );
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

