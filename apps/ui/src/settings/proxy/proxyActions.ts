// What the section's controls do: save a change, save a manual proxy, choose a mode.

import type { ProxyMode, SettingsPatchParams } from "../../engine/rpc.gen";
import type { EngineSettingsStore } from "../engine";
import type { createHold, TypedProxy } from "./hold";
import type { ProxyKeys } from "./keys";
import type { createRefusals } from "./refusals";
import { manualChange } from "./manual";

export interface ActionContext {
  engine: EngineSettingsStore;
  hold: ReturnType<typeof createHold>;
  refusals: ReturnType<typeof createRefusals>;
  keys: () => ProxyKeys | undefined;
  mode: () => ProxyMode;
  isHolding: () => boolean;
}

const isUsable = (host: unknown, port: unknown) => host !== undefined && port !== undefined;

export function proxyActions(context: ActionContext) {
  const { engine, hold, refusals, keys } = context;
  const save = async (changes: SettingsPatchParams): Promise<void> => {
    const seen = refusals.mark();
    const error = await engine.tryPatch(changes);
    if (error !== undefined) {
      refusals.refuse(error, changes, seen);
      return;
    }
    refusals.clear();
    if ("proxy.mode" in changes) {
      hold.setWantsManual(false);
    }
  };
  const saveManual = async (typed: TypedProxy): Promise<void> => {
    const change = manualChange(typed, hold.typed(), keys());
    if (change === undefined) {
      hold.remember(typed);
      return;
    }
    hold.forgetTyped();
    await save(context.isHolding() ? { ...change, "proxy.mode": "manual" } : change);
  };
  const choose = async (next: ProxyMode): Promise<void> => {
    hold.forgetTyped();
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
