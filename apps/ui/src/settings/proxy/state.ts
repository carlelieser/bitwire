import { createEffect } from "solid-js";

import type { ProxyMode, SettingsPatchParams, SettingsView } from "../../engine/rpc.gen";
import type { EngineSettingsStore } from "../engine";
import { holdOf, type ProxyHold, storedKeys, type TypedProxy } from "./hold";
import { type ProxyKeys, proxyKeysOf } from "./keys";
import { proxyActions } from "./proxyActions";
import { isComplete } from "./manual";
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

function withHeld(view: SettingsView, held: TypedProxy): SettingsView {
  return {
    ...view,
    "proxy.manual.type": held.kind ?? view["proxy.manual.type"],
    "proxy.remote_dns": held.isRemoteDns ?? view["proxy.remote_dns"],
  };
}

function heldOf(changes: SettingsPatchParams): TypedProxy {
  const held: TypedProxy = {};
  if (changes["proxy.manual.type"] !== undefined) {
    held.kind = changes["proxy.manual.type"];
  }
  if (changes["proxy.remote_dns"] !== undefined) {
    held.isRemoteDns = changes["proxy.remote_dns"];
  }
  return held;
}

function heldStoreOf(engine: EngineSettingsStore, hold: ProxyHold): EngineSettingsStore {
  return {
    ...engine,
    view: () => {
      const view = engine.view();
      return view === undefined ? undefined : withHeld(view, hold.typed());
    },
    patch: async (changes) => {
      if (isComplete({}, storedKeys(engine))) {
        hold.drop(heldOf(changes));
        return engine.patch(changes);
      }
      hold.remember(heldOf(changes));
      return undefined;
    },
  };
}

/**
 * Choosing Manual while the host or the port is not saved keeps the earlier mode
 * in force; what is set meanwhile is held and sent together once host and port
 * are both valid.
 */
export function createProxyState(engine: EngineSettingsStore) {
  const hold = holdOf(engine);
  const keys = (): ProxyKeys | undefined => {
    const view = engine.view();
    return view === undefined ? undefined : proxyKeysOf(withHeld(view, hold.typed()));
  };
  const mode = (): ProxyMode => keys()?.mode ?? "system";
  const isHolding = () => hold.isManualChosen() && mode() !== "manual";
  const shownMode = (): ProxyMode => (isHolding() ? "manual" : mode());
  const refusals = createRefusals((field) => isFieldShown(field, shownMode(), keys()));
  createEffect(() => mode() === "manual" && hold.setManualChosen(false));
  createEffect(() => engine.resets() > 0 && refusals.clear());
  const actions = proxyActions({ engine, hold, refusals, keys, mode, isHolding });
  const isSaved = () => isComplete({}, storedKeys(engine));
  return {
    keys,
    heldEngine: heldStoreOf(engine, hold),
    shownMode,
    /** Manual is only chosen in the window, and the proxy has no host or no port saved yet. */
    isMissing: () => isHolding() && keys() !== undefined && !isSaved(),
    isUnset: () => mode() === "manual" && keys() !== undefined && !isSaved(),
    hostText: () => hold.typed().host ?? keys()?.host ?? "",
    portText: () => String(hold.typed().port ?? keys()?.port ?? ""),
    problemOf: refusals.problemOf,
    unsentOf: refusals.unsentOf,
    edited: refusals.edited,
    /** `Esc` in the host or port: what was typed and its refusal go, and the value in force comes back. */
    discard: (field: "host" | "port") => {
      refusals.edited(field);
      hold.drop(field === "host" ? { host: hold.typed().host } : { port: hold.typed().port });
    },
    ...actions,
  };
}

export type ProxyState = ReturnType<typeof createProxyState>;
