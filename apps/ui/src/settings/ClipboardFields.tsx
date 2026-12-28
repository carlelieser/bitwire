import { createSignal, Show } from "solid-js";

import { accessMessage } from "../clipboard/accessMessage";
import { Switch, TagList } from "../components";
import type { Problem } from "../engine/errors";
import type { Shell } from "../shell";
import { createAsked, type OnForward, windowForward } from "./asked";
import type { EngineSettingsStore } from "./engine";
import { Row } from "./Row";
import { message } from "../i18n";

export interface ClipboardSettingProps {
  engine: EngineSettingsStore;
  shell: Pick<Shell, "clipboardAccess">;
  label: string;
  onForward?: OnForward;
}

/** While the monitor is on, what the system lets it do is asked again each time the window comes forward. */
export function ClipboardSetting(props: ClipboardSettingProps) {
  const [problem, setProblem] = createSignal<Problem>();
  const isOn = () => props.engine.view()?.["clipboard.enabled"] === true;
  const access = createAsked(() => props.shell.clipboardAccess(), isOn, props.onForward ?? windowForward);
  const accessMessageResult = () => accessMessage(access());
  const patch = async (changes: Parameters<EngineSettingsStore["patch"]>[0]) => setProblem(await props.engine.patch(changes));
  return (
    <Row
      label={props.label}
      messageId="clipboard.enabled-message"
      problem={problem()}
      warning={accessMessageResult()?.kind === "warning" ? accessMessageResult()?.text : undefined}
      note={accessMessageResult()?.kind === "note" ? accessMessageResult()?.text : undefined}
      fixedBy={props.engine.fixedBy("clipboard.enabled")}
    >
      <Switch label={props.label} isOn={isOn()} disabled={!props.engine.isEditable("clipboard.enabled")} onChange={(next) => void patch({ "clipboard.enabled": next })} />
      <Show when={isOn()}>
        <TagList
          label={message("settings-clipboard-extensions-label")}
          placeholder={message("settings-clipboard-extensions-placeholder")}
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
