// The **Custom…** window of the tray's **Speed limit** submenu (FEATURES §5
// "Tray and menu bar"): a number and KB/s or MB/s.

import { createMemo, Show } from "solid-js";

import { Button, Panel, ToastHost, toasts } from "../components";
import { ConnectionBanner } from "../engine/ConnectionBanner";
import { EngineApi } from "../engine/rpc.gen";
import { createConnection } from "../engine/session";
import type { EngineInfo, EngineTransport } from "../engine/transport";
import type { Shell } from "../shell";
import { createLimitForm } from "./createLimitForm";
import { LimitFields } from "./LimitFields";
import { createSpeedLimit } from "./speedLimit";

export interface LimitWindowProps {
  transport: EngineTransport;
  shell: Shell;
}

export function LimitWindow(props: LimitWindowProps) {
  const engine = createConnection(props.transport);
  /** The last session, so what was typed stays while the engine is away. */
  const session = createMemo<EngineInfo | undefined>((previous) => {
    const current = engine.connection();
    return current.kind === "connected" ? current.info : previous;
  });
  return (
    <>
      <ToastHost queue={toasts} />
      <ConnectionBanner connection={engine.connection()} onRestart={engine.restart} />
      <Show when={session()} keyed>
        <LimitPanel {...props} isConnected={engine.isConnected} />
      </Show>
    </>
  );
}

function LimitPanel(props: LimitWindowProps & { isConnected: () => boolean }) {
  const limit = createSpeedLimit(new EngineApi(props.transport), props.transport, props.isConnected);
  const close = () => void props.shell.closeLimitWindow();
  const form = createLimitForm({ initial: limit.current, apply: limit.set, onDone: close });
  const footer = (
    <>
      <Button onClick={close}>Cancel</Button>
      <Button variant="primary" disabled={!form.canSubmit() || !props.isConnected()} onClick={() => void form.submit()}>
        Set limit
      </Button>
    </>
  );
  return (
    <Panel title="Custom speed limit" onClose={close} footer={footer}>
      <LimitFields form={form} idPrefix="limit-window" label="Speed limit" isAutofocus />
    </Panel>
  );
}
