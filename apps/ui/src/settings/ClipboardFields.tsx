// The clipboard monitor: its switch, and while it is on the extensions it
// offers (FEATURES F-1.2, §5 "Settings").

import { createResource, createSignal, Show } from "solid-js";

import { accessMessage } from "../clipboard/accessMessage";
import { Switch, TagList } from "../components";
import type { Shell } from "../shell";
import type { EngineSettingsStore } from "./engine";
import { Row } from "./Row";

export function ClipboardSetting(props: { engine: EngineSettingsStore; shell: Shell; label: string }) {
  const [problem, setProblem] = createSignal<string>();
  const isOn = () => props.engine.view()?.["clipboard.enabled"] === true;
  const [access] = createResource(isOn, (on) => (on ? props.shell.clipboard.access() : undefined));
  const message = () => accessMessage(access());
  const patch = async (changes: Parameters<EngineSettingsStore["patch"]>[0]) => setProblem(await props.engine.patch(changes));
  return (
    <Row
      label={props.label}
      messageId="clipboard.enabled-message"
      problem={problem()}
      warning={message()?.kind === "warning" ? message()?.text : undefined}
      note={message()?.kind === "note" ? message()?.text : undefined}
      fixedBy={props.engine.fixedBy("clipboard.enabled")}
    >
      <Switch label={props.label} isOn={isOn()} disabled={!props.engine.isEditable("clipboard.enabled")} onChange={(next) => void patch({ "clipboard.enabled": next })} />
      <Show when={isOn()}>
        <TagList
          label="Clipboard extensions"
          placeholder="Add an extension"
          values={props.engine.view()?.["clipboard.extensions"] ?? []}
          disabled={!props.engine.isEditable("clipboard.extensions")}
          isInvalid={problem() !== undefined}
          describedBy="clipboard.enabled-message"
          onChange={(values) => void patch({ "clipboard.extensions": values })}
        />
      </Show>
    </Row>
  );
}
