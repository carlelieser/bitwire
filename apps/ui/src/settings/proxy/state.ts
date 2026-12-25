// What the Proxies section holds beyond the engine's settings: the Manual
// mode the person chose before a host and port can be used, the valid host or
// port typed so far, and the refusal the last change got (P-47 point 2).

import { createEffect } from "solid-js";

import type { ProxyMode } from "../../engine/rpc.gen";
import type { EngineSettingsStore } from "../engine";
import { createHold } from "./hold";
import { type ProxyKeys, proxyKeysOf } from "./keys";
import { proxyActions } from "./proxyActions";
import { createRefusals } from "./refusals";
import type { ProxyField } from "./refusal";

function isFieldShown(field: ProxyField, mode: ProxyMode, keys: ProxyKeys | undefined): boolean {
  switch (field) {
    case "mode":
      return true;
    case "bypass":
      return mode !== "none";
    case "remoteDns":
      return mode === "manual" && keys?.kind === "socks5";
    default:
      return mode === "manual";
  }
}

/**
 * The section's state. Choosing Manual while the host or the port is not saved
 * keeps the earlier mode in force and the choice here; the host and port typed
 * are sent together, with the mode, when both are valid.
 */
export function createProxyState(engine: EngineSettingsStore) {
  const hold = createHold(engine.resets);
  const keys = (): ProxyKeys | undefined => {
    const view = engine.view();
    return view === undefined ? undefined : proxyKeysOf(view);
  };
  const mode = (): ProxyMode => keys()?.mode ?? "system";
  const isHolding = () => hold.wantsManual() && mode() !== "manual";
  const shownMode = (): ProxyMode => (isHolding() ? "manual" : mode());
  const refusals = createRefusals((field) => isFieldShown(field, shownMode(), keys()));
  createEffect(() => mode() === "manual" && hold.setWantsManual(false));
  createEffect(() => engine.resets() > 0 && refusals.clear());
  const actions = proxyActions({
    engine,
    hold,
    refusals,
    keys,
    mode,
    isHolding,
  });
  const isSaved = () => keys()?.host !== undefined && keys()?.port !== undefined;
  return {
    keys,
    shownMode,
    /** Manual is shown but the proxy has no host or no port saved yet. */
    isMissing: () => shownMode() === "manual" && keys() !== undefined && !isSaved(),
    hostText: () => hold.typed().host ?? keys()?.host ?? "",
    portText: () => String(hold.typed().port ?? keys()?.port ?? ""),
    problemOf: refusals.problemOf,
    edited: refusals.edited,
    ...actions,
  };
}

export type ProxyState = ReturnType<typeof createProxyState>;
