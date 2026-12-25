// What the Proxies section holds beyond the engine's settings: the Manual
// mode the person chose before a host and port can be used, and the refusal
// the last change got (P-47 point 2).

import { createEffect, createSignal, on } from "solid-js";

import type { ProxyMode, SettingsPatchParams } from "../../engine/rpc.gen";
import { type ProxyKeys, proxyKeysOf } from "../../proxy/keys";
import type { EngineSettingsStore } from "../engine";
import { type ProxyField, type ProxyRefusal, proxyRefusal } from "./refusal";

/**
 * The section's state. Choosing Manual while the host or the port is not set
 * keeps the earlier mode in force and the choice here; once a save leaves both
 * set, the same patch carries the mode, so the engine never sees a Manual
 * without them.
 */
export function createProxyState(engine: EngineSettingsStore) {
  const [wantsManual, setWantsManual] = createSignal(false);
  const [refusal, setRefusal] = createSignal<ProxyRefusal>();
  const keys = (): ProxyKeys | undefined => {
    const view = engine.view();
    return view === undefined ? undefined : proxyKeysOf(view);
  };
  const mode = (): ProxyMode => keys()?.mode ?? "system";
  const isHolding = () => wantsManual() && mode() !== "manual";
  createEffect(() => mode() === "manual" && setWantsManual(false));
  createEffect(
    on(
      engine.resets,
      () => {
        setWantsManual(false);
        setRefusal(undefined);
      },
      { defer: true },
    ),
  );
  const save = async (changes: SettingsPatchParams): Promise<void> => {
    const error = await engine.tryPatch(changes);
    if (error !== undefined) {
      setRefusal(proxyRefusal(error, changes));
      return;
    }
    setRefusal(undefined);
    if ("proxy.mode" in changes) {
      setWantsManual(false);
    }
  };
  const completesManual = (changes: SettingsPatchParams): boolean => {
    const host = changes["proxy.manual.host"] ?? keys()?.host;
    const port = changes["proxy.manual.port"] ?? keys()?.port;
    return host !== undefined && port !== undefined;
  };
  return {
    keys,
    /** The mode the section shows: Manual while it waits for a host and a port. */
    shownMode: (): ProxyMode => (isHolding() ? "manual" : mode()),
    isHolding,
    /** The refusal shown under `field`. */
    problemOf: (field: ProxyField): string | undefined => (refusal()?.field === field ? refusal()?.text : undefined),
    /** The person is typing in `field`: a refusal of it is out of date. */
    edited: (field: ProxyField) => refusal()?.field === field && setRefusal(undefined),
    /** A change of the manual proxy's host or port, with the mode when it finishes what Manual needs. */
    saveManual: (changes: SettingsPatchParams) => save(isHolding() && completesManual(changes) ? { ...changes, "proxy.mode": "manual" } : changes),
    save,
    choose: async (next: ProxyMode): Promise<void> => {
      const k = keys();
      if (next === "manual" && (k?.host === undefined || k.port === undefined)) {
        setWantsManual(true);
        setRefusal(undefined);
        return;
      }
      setWantsManual(false);
      if (next !== mode()) {
        await save({ "proxy.mode": next });
      }
    },
  };
}

export type ProxyState = ReturnType<typeof createProxyState>;
