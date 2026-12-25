// What the section's controls do: save a change, save a manual proxy, choose a mode.

import type { ProxyMode, SettingsPatchParams } from "../../engine/rpc.gen";
import type { EngineSettingsStore } from "../engine";
import type { ProxyHold, TypedProxy } from "./hold";
import type { ProxyKeys } from "./keys";
import type { createRefusals } from "./refusals";
import { isComplete, manualChange } from "./manual";

export interface ActionContext {
  engine: EngineSettingsStore;
  hold: ProxyHold;
  refusals: ReturnType<typeof createRefusals>;
  keys: () => ProxyKeys | undefined;
  mode: () => ProxyMode;
  isHolding: () => boolean;
}

const isUsable = (host: unknown, port: unknown) => host !== undefined && port !== undefined;

export function proxyActions(context: ActionContext) {
  const { engine, hold, refusals, keys } = context;
  /** Sends `changes`; true when the engine took them. */
  const save = async (changes: SettingsPatchParams): Promise<boolean> => {
    const seen = refusals.mark();
    const error = await engine.tryPatch(changes);
    if (error !== undefined) {
      refusals.refuse(error, changes, seen);
      return false;
    }
    refusals.clear();
    if ("proxy.mode" in changes) {
      hold.setWantsManual(false);
    }
    return true;
  };
  const saveManual = async (typed: TypedProxy): Promise<void> => {
    const held = { ...hold.typed(), ...typed };
    const change = manualChange(typed, hold.typed(), keys());
    if (change === undefined) {
      hold.remember(typed);
      return;
    }
    const isSaved = await save(context.isHolding() ? { ...change, "proxy.mode": "manual" } : change);
    if (isSaved) {
      hold.forgetTyped();
    } else if (!isComplete({}, keys())) {
      hold.remember(held);
    }
  };
  const choose = async (next: ProxyMode): Promise<void> => {
    if (next !== "manual") {
      hold.forgetTyped();
    }
    if (next === "manual" && !isUsable(keys()?.host, keys()?.port)) {
      hold.setWantsManual(true);
      refusals.clear();
      return;
    }
    hold.setWantsManual(false);
    if (next !== context.mode()) {
      await save({ "proxy.mode": next });
    }
  };
  return { save, saveManual, choose };
}
