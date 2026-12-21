// The update settings, and **Check now** with its result.

import { createSignal, Show } from "solid-js";

import { Button, Switch } from "../components";
import type { UpdateChannel } from "../engine/rpc.gen";
import type { Shell } from "../shell";
import { canCheck, createUpdates, resultText } from "../update/status";
import type { EngineSettingsStore } from "./engine";
import { Row } from "./Row";

export const CHANNELS: { value: UpdateChannel; label: string }[] = [
  { value: "stable", label: "Stable" },
  { value: "beta", label: "Beta" },
];

export function UpdateCheckSetting(props: { engine: EngineSettingsStore; label: string }) {
  const [problem, setProblem] = createSignal<string>();
  const change = async (isOn: boolean) => setProblem(await props.engine.patch({ "update.check": isOn }));
  return (
    <Row label={props.label} messageId="update.check-message" problem={problem()} fixedBy={props.engine.fixedBy("update.check")}>
      <Switch label={props.label} isOn={props.engine.view()?.["update.check"] ?? false} disabled={!props.engine.isEditable("update.check")} onChange={(isOn) => void change(isOn)} />
    </Row>
  );
}

export function CheckNow(props: { shell: Shell; engine: EngineSettingsStore; label: string }) {
  const updates = createUpdates(props.shell);
  return (
    <Row label={props.label} messageId="update-message" problem={updates.problem()} note={resultText(updates.status())}>
      <Show
        when={updates.status().kind === "ready"}
        fallback={
          <Button disabled={!props.engine.isReady() || !canCheck(updates.status())} onClick={() => void updates.check()}>
            Check now
          </Button>
        }
      >
        <Button onClick={() => void updates.install()}>Restart to update</Button>
      </Show>
    </Row>
  );
}
