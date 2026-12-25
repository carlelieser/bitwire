// What the Settings window keeps while a manual proxy is not usable yet
// (P-47 point 2): that the person chose Manual, and the valid values typed so
// far. It lives as long as the window, so moving to another section and back
// loses nothing; closing Settings drops it.

import { createEffect, createRoot, createSignal, on } from "solid-js";

import type { ProxyKind } from "../../engine/rpc.gen";
import type { EngineSettingsStore } from "../engine";
import { type ProxyKeys, proxyKeysOf } from "./keys";

export interface TypedProxy {
  host?: string;
  port?: number;
  kind?: ProxyKind;
  isRemoteDns?: boolean;
}

const KEYS = ["host", "port", "kind", "isRemoteDns"] as const;

/** The keys of `typed` whose stored value differs between `before` and `after`. */
function changedOutside(before: ProxyKeys | undefined, after: ProxyKeys | undefined): (typeof KEYS)[number][] {
  return KEYS.filter((key) => before?.[key] !== after?.[key]);
}

/** The proxy keys as the engine holds them, with nothing the person typed laid over them. */
export function storedKeys(engine: EngineSettingsStore): ProxyKeys | undefined {
  const view = engine.view();
  return view === undefined ? undefined : proxyKeysOf(view);
}

function createHold(engine: EngineSettingsStore) {
  const [wantsManual, setWantsManual] = createSignal(false);
  const [typed, setTyped] = createSignal<TypedProxy>({});
  const forgetTyped = () => setTyped({});
  createEffect(on(engine.resets, () => (setWantsManual(false), forgetTyped()), { defer: true }));
  createEffect(
    on(
      () => storedKeys(engine),
      (now, before) => {
        const gone = changedOutside(before, now);
        setTyped((last) => Object.fromEntries(Object.entries(last).filter(([key]) => !gone.includes(key as (typeof KEYS)[number]))));
        if (now?.host !== undefined && now.port !== undefined) {
          setWantsManual(false);
        }
      },
      { defer: true },
    ),
  );
  return { wantsManual, setWantsManual, typed, forgetTyped, remember: (next: TypedProxy) => setTyped((last) => ({ ...last, ...next })) };
}

export type ProxyHold = ReturnType<typeof createHold>;

const HOLDS = new WeakMap<EngineSettingsStore, ProxyHold>();

/** The window's hold, made the first time a section asks for it and kept until the window's store goes. */
export function holdOf(engine: EngineSettingsStore): ProxyHold {
  const existing = HOLDS.get(engine);
  if (existing !== undefined) {
    return existing;
  }
  const made = createRoot(() => createHold(engine));
  HOLDS.set(engine, made);
  return made;
}
