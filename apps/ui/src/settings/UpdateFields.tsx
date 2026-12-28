import { Show } from "solid-js";

import { Button } from "../components";
import { message } from "../i18n";
import type { UpdateChannel } from "../engine/rpc.gen";
import type { Shell } from "../shell";
import { canCheck, createUpdates, resultText } from "../update/status";
import type { EngineSettingsStore } from "./engine";
import { Row } from "./Row";

export const CHANNELS: { value: UpdateChannel; label: string }[] = [
  { value: "stable", label: message("settings-update-channel-stable") },
  { value: "beta", label: message("settings-update-channel-beta") },
];

export function CheckNow(props: { shell: Shell; engine: EngineSettingsStore; label: string }) {
  const updates = createUpdates(props.shell);
  return (
    <Row label={props.label} messageId="update-message" problem={updates.problem()} note={resultText(updates.status())}>
      <Show
        when={updates.status().kind === "ready"}
        fallback={
          <Button disabled={!props.engine.isReady() || !canCheck(updates.status())} onClick={() => void updates.check()}>
            {message("settings-check-now")}
          </Button>
        }
      >
        <Button onClick={() => void updates.install()}>{message("settings-restart-to-update")}</Button>
      </Show>
    </Row>
  );
}
