// The update channels, and **Check now** with its result.

import { Show } from "solid-js";

import { Button } from "../components";
import type { UpdateChannel } from "../engine/rpc.gen";
import type { Shell } from "../shell";
import { canCheck, createUpdates, resultText } from "../update/status";
import type { EngineSettingsStore } from "./engine";
import { Row } from "./Row";

export const CHANNELS: { value: UpdateChannel; label: string }[] = [
  { value: "stable", label: "Stable" },
  { value: "beta", label: "Beta" },
];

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
