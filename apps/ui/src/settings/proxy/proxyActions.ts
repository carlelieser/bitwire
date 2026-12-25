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

type Save = (changes: SettingsPatchParams) => Promise<boolean>;

const isUsable = (host: unknown, port: unknown) => host !== undefined && port !== undefined;

async function saveChanges({ engine, hold, refusals }: ActionContext, changes: SettingsPatchParams): Promise<boolean> {
  const seen = refusals.mark();
  const error = await engine.tryPatch(changes);
  if (error !== undefined) {
    refusals.refuse(error, changes, seen);
    return false;
  }
  refusals.clear();
  if ("proxy.mode" in changes) {
    hold.setManualChosen(false);
  }
  return true;
}

async function saveManualChange(context: ActionContext, save: Save, typed: TypedProxy): Promise<void> {
  const { hold, keys, isHolding } = context;
  const change = manualChange(typed, hold.typed(), keys());
  if (change === undefined) {
    hold.remember(typed);
    return;
  }
  const send = hold.begin({ ...hold.typed(), ...typed }, change);
  if (await save(isHolding() ? { ...change, "proxy.mode": "manual" } : change)) {
    hold.settle(send);
  } else if (isComplete({}, keys())) {
    hold.end(send);
  } else {
    hold.restore(send);
  }
  const next = sendLeft(context, save);
  if (next !== undefined) {
    await next;
  }
}

/** Waits for the saved proxy to have a host and a port; a refusal drops the held values. */
function sendLeft({ hold, keys }: ActionContext, save: Save): Promise<void> | undefined {
  const { kind, isRemoteDns } = hold.typed();
  const left: TypedProxy = { kind, isRemoteDns };
  if ((kind === undefined && isRemoteDns === undefined) || !isComplete({}, keys())) {
    return undefined;
  }
  return sendHeld(hold, save, left, manualChange(left, {}, keys()));
}

async function sendHeld(hold: ProxyHold, save: Save, left: TypedProxy, change: SettingsPatchParams | undefined): Promise<void> {
  if (change === undefined) {
    return;
  }
  const send = hold.begin(left, change);
  if (await save(change)) {
    hold.settle(send);
  } else {
    hold.end(send);
    hold.drop(left);
  }
}

async function chooseMode({ hold, refusals, keys, mode }: ActionContext, save: Save, next: ProxyMode): Promise<void> {
  if (next === "manual" && !isUsable(keys()?.host, keys()?.port)) {
    hold.setManualChosen(true);
    refusals.clear();
    return;
  }
  hold.setManualChosen(false);
  if (next !== mode()) {
    await save({ "proxy.mode": next });
  }
}

export function proxyActions(context: ActionContext) {
  const save: Save = (changes) => saveChanges(context, changes);
  return {
    save,
    saveManual: (typed: TypedProxy) => saveManualChange(context, save, typed),
    choose: (next: ProxyMode) => chooseMode(context, save, next),
  };
}
