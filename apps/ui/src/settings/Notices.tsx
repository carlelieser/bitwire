import { createResource, For, Show } from "solid-js";

import { InlineAlert, Prose } from "../components";
import { message } from "../i18n";
import type { Shell } from "../shell";
import type { SectionId } from "./catalog";
import { configNotPrivate, configNotPrivateText } from "./configNotPrivate";
import type { EngineSettingsStore } from "./engine";
import { createLeftOver, leftOverText } from "./leftOver";
import { startAlerts } from "./pairs";

export function StartWarnings(props: { engine: EngineSettingsStore; section: SectionId }) {
  return <For each={startAlerts(props.engine.view()?.startWarnings, props.section)}>{(text) => <InlineAlert severity="warning">{text}</InlineAlert>}</For>;
}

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

export function LeftOverNotice(props: { shell: Shell }) {
  const left = createLeftOver(props.shell, localStorage);
  return (
    <Show when={left.notice()}>
      {(leftOver) => (
        <InlineAlert severity="info" action={{ label: message("settings-dismiss"), onClick: left.dismiss }}>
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
      <InlineAlert severity="info">{message("settings-no-tray-icons")}</InlineAlert>
    </Show>
  );
}

