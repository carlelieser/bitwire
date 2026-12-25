import { createSignal, For, Match, Show, Switch } from "solid-js";

import { Button, Prose, toasts, Value } from "../components";
import { message } from "../i18n";
import type { Shell } from "../shell";
import { canCheck, createUpdates, resultText } from "../update/status";
import type { Connection } from "./connection";
import { failureMessage, lastStop, startActions, type StartAction, startWithDefaultSettings } from "./failure";

export type FailedConnection = Extract<Connection, { kind: "failed" }>;

/** The full-window error when the engine did not start (FEATURES §5 "Engine connection"). `onJoin` joins a session another window opened, as a reconnect does (#462). */
export function StartFailed(props: { failure: FailedConnection; shell: Shell; onRestart: () => void; onJoin?: () => void }) {
  const [refusal, setRefusal] = createSignal<string>();
  const updates = createUpdates(props.shell);
  const isNewerData = () => props.failure.reason === "newerData";
  const startWithDefaults = async () => {
    const pressed = await startWithDefaultSettings(props.shell, toasts, props.failure.generation ?? 0);
    setRefusal(pressed.kind === "refused" ? pressed.cause : undefined);
    if (pressed.kind === "skipped" && pressed.reason === "connected") {
      props.onJoin?.();
    }
  };
  const run = async (action: StartAction) => {
    if (action === "restart") {
      props.onRestart();
    } else if (action === "checkForUpdates") {
      await updates.check();
    } else {
      await startWithDefaults();
    }
  };
  return (
    <div class="start-failed" role="alert">
      <h1 class="title">{isNewerData() ? <Value>{props.failure.cause}</Value> : message("engine-start-failed-title")}</h1>
      <Show when={!isNewerData()}>
        <p>
          <Cause failure={props.failure} />
        </p>
      </Show>
      <Show when={lastStop(props.failure.endedBy)}>
        {(line) => (
          <p>
            <Prose text={line()} />
          </p>
        )}
      </Show>
      <Show when={refusal()}>
        {(why) => (
          <p>
            <Value>{why()}</Value>
          </p>
        )}
      </Show>
      <Show when={isNewerData()}>
        <UpdateResult updates={updates} />
      </Show>
      <div class="actions">
        <For each={startActions(props.failure.reason)}>
          {(action) => (
            <Show when={action.id !== "checkForUpdates" || updates.status().kind !== "ready"}>
              <Button variant={action.id === "restart" ? "primary" : undefined} disabled={action.id === "checkForUpdates" && !canCheck(updates.status())} onClick={() => void run(action.id)}>
                {action.label}
              </Button>
            </Show>
          )}
        </For>
        <Show when={isNewerData() && updates.status().kind === "ready"}>
          <Button variant="primary" onClick={() => void updates.install()}>
            {message("engine-restart-to-update")}
          </Button>
        </Show>
      </div>
    </div>
  );
}

/** The shell's cause, as a value; for an engine that keeps stopping, which has none, the catalogue's sentence. */
function Cause(props: { failure: FailedConnection }) {
  return (
    <Show when={props.failure.reason === "engineKeepsStopping"} fallback={<Value>{props.failure.cause}</Value>}>
      {failureMessage(props.failure)}
    </Show>
  );
}

/** What the check found, or why it came to nothing: the shell's reason, as a value. */
function UpdateResult(props: { updates: ReturnType<typeof createUpdates> }) {
  return (
    <Switch>
      <Match when={props.updates.problem()}>
        {(problem) => (
          <p role="status">
            <Value>{problem()}</Value>
          </p>
        )}
      </Match>
      <Match when={resultText(props.updates.status())}>{(text) => (
          <p role="status">
            <Prose text={text()} />
          </p>
        )}</Match>
    </Switch>
  );
}
