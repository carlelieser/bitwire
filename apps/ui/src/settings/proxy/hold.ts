// Holds that the person chose Manual, and the valid values typed so far, while a
// manual proxy is not usable yet. It lives as long as the window, so moving to
// another section or mode and back loses nothing.
//
// A held value belongs to the stored proxy it was made against (#533): a
// change from outside that differs from that snapshot drops every held value.

import { createEffect, createSignal, on, untrack } from "solid-js";

import type { ProxyKind, SettingsPatchParams } from "../../engine/rpc.gen";
import type { EngineSettingsStore } from "../engine";
import { type ProxyKeys, proxyKeysOf } from "./keys";
import { afterChange, isSameSnapshot, type Snapshot, snapshotOf } from "./snapshot";

export interface TypedProxy {
  host?: string;
  port?: number;
  kind?: ProxyKind;
  isRemoteDns?: boolean;
}

export interface ProxySend {
  snapshot: Snapshot | undefined;
  expected: Snapshot | undefined;
  sent: TypedProxy;
}

const isEmpty = (typed: TypedProxy) => Object.values(typed).every((value) => value === undefined);

function withoutSent(typed: TypedProxy, sent: TypedProxy): TypedProxy {
  const left = { ...typed };
  for (const key of Object.keys(sent) as (keyof TypedProxy)[]) {
    if (left[key] === sent[key]) {
      delete left[key];
    }
  }
  return left;
}

export function storedKeys(engine: EngineSettingsStore): ProxyKeys | undefined {
  const view = engine.view();
  return view === undefined ? undefined : proxyKeysOf(view);
}

function createHeld(engine: EngineSettingsStore) {
  const [typed, setTyped] = createSignal<TypedProxy>({});
  const sends = new Set<ProxySend>();
  let snapshot: Snapshot | undefined;
  const stored = () => snapshotOf(storedKeys(engine));
  const set = (next: TypedProxy) => {
    if (isEmpty(untrack(typed))) {
      snapshot = stored();
    }
    setTyped(isEmpty(next) ? {} : next);
  };
  const isOwn = (now: Snapshot | undefined) => isSameSnapshot(now, snapshot) || [...sends].some((send) => isSameSnapshot(now, send.expected));
  return {
    typed,
    isOutside: (now: Snapshot | undefined) => !isEmpty(untrack(typed)) && !isOwn(now),
    forget: () => (setTyped({}), (snapshot = undefined)),
    remember: (next: TypedProxy) => set({ ...untrack(typed), ...next }),
    drop: (gone: TypedProxy) => set(withoutSent(untrack(typed), gone)),
    begin: (sent: TypedProxy, changes: SettingsPatchParams): ProxySend => {
      const send = { snapshot: stored(), expected: afterChange(stored(), changes), sent };
      sends.add(send);
      return send;
    },
    /** A value chosen while the send was out is now held against the new stored proxy. */
    settle: (send: ProxySend) => {
      sends.delete(send);
      const left = withoutSent(untrack(typed), send.sent);
      setTyped(left);
      snapshot = isEmpty(left) ? undefined : stored();
    },
    /** The values come back only if the stored proxy is as it was when the send went out. */
    restore: (send: ProxySend) => {
      sends.delete(send);
      if (isSameSnapshot(stored(), send.snapshot)) {
        set({ ...send.sent, ...untrack(typed) });
      }
    },
    end: (send: ProxySend) => sends.delete(send),
  };
}

function createHold(engine: EngineSettingsStore) {
  const [isManualChosen, setManualChosen] = createSignal(false);
  const { isOutside, forget, ...held } = createHeld(engine);
  createEffect(on(engine.resets, () => (setManualChosen(false), forget()), { defer: true }));
  createEffect(
    on(
      () => storedKeys(engine),
      (now) => {
        if (isOutside(snapshotOf(now))) {
          forget();
        }
        if (now?.host !== undefined && now.port !== undefined) {
          setManualChosen(false);
        }
      },
      { defer: true },
    ),
  );
  return { isManualChosen, setManualChosen, ...held };
}

export type ProxyHold = ReturnType<typeof createHold>;

const HOLDS = new WeakMap<EngineSettingsStore, ProxyHold>();

export function holdOf(engine: EngineSettingsStore): ProxyHold {
  const existing = HOLDS.get(engine);
  if (existing !== undefined) {
    return existing;
  }
  const made = engine.own(() => createHold(engine));
  HOLDS.set(engine, made);
  return made;
}
