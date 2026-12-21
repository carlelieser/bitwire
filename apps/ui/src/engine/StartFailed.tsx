import { createSignal, For, Show } from "solid-js";

import { Button, toasts } from "../components";
import type { Shell } from "../shell";
import type { Connection } from "./connection";
import { startActions, type StartAction, startWithDefaultSettings } from "./failure";

export type FailedConnection = Extract<Connection, { kind: "failed" }>;

/** The full-window error when the engine did not start (FEATURES §5 "Engine connection"). */
export function StartFailed(props: { failure: FailedConnection; shell: Shell; onRestart: () => void }) {
  const [refusal, setRefusal] = createSignal<string>();
  const run = async (action: StartAction) => {
    if (action === "restart") {
      props.onRestart();
      return;
    }
    setRefusal(await startWithDefaultSettings(props.shell, toasts));
  };
  return (
    <div class="start-failed" role="alert">
      <h1 class="title">Bitwire couldn't start the engine.</h1>
      <p>{props.failure.cause}</p>
      <Show when={refusal()}>{(why) => <p>{why()}</p>}</Show>
      <div class="actions">
        <For each={startActions(props.failure.reason)}>
          {(action) => (
            <Button variant={action.id === "restart" ? "primary" : undefined} onClick={() => void run(action.id)}>
              {action.label}
            </Button>
          )}
        </For>
      </div>
    </div>
  );
}
