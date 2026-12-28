// The **Custom…** window of the tray's **Speed limit** submenu (FEATURES §5
// "Tray and menu bar"): a number and KB/s or MB/s.

import { createMemo, Show } from "solid-js";

import { Button, Panel, ToastHost, toasts } from "../components";
import { ConnectionBanner } from "../engine/ConnectionBanner";
import { EngineApi } from "../engine/rpc.gen";
import { createConnection } from "../engine/session";
import type { EngineTransport } from "../engine/transport";
import { message } from "../i18n";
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
  /** Whether the window has been connected once: the panel mounts then and is never built again, so what was typed stays across a reconnect, and the limit is read again for each connection (#441, #627). */
  const hasConnected = createMemo<boolean>((was) => was || engine.connection().kind === "connected", false);
  return (
    <>
      <ToastHost queue={toasts} />
      <ConnectionBanner connection={engine.connection()} onRestart={engine.restart} mainRegion={() => document.getElementById("limit-window-amount")} />
      <Show when={hasConnected()}>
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
      <Button onClick={close}>{message("limits-cancel")}</Button>
      <Button variant="primary" disabled={!form.canSubmit() || !props.isConnected()} onClick={() => void form.submit()}>
        {message("limits-set-limit")}
      </Button>
    </>
  );
  return (
    <Panel title={message("limits-custom-speed-limit")} onClose={close} footer={footer}>
      <LimitFields form={form} idPrefix="limit-window" label={message("limits-speed-limit")} isAutofocus />
    </Panel>
  );
}
