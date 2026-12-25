// What the section keeps while a manual proxy is not usable yet (P-47 point 2):
// that the person chose Manual, and the valid host or port typed so far.

import { createEffect, createSignal, on } from "solid-js";

export interface TypedProxy {
  host?: string;
  port?: number;
}

export function createHold(resets: () => number) {
  const [wantsManual, setWantsManual] = createSignal(false);
  const [typed, setTyped] = createSignal<TypedProxy>({});
  const forgetTyped = () => setTyped({});
  createEffect(
    on(
      resets,
      () => {
        setWantsManual(false);
        forgetTyped();
      },
      { defer: true },
    ),
  );
  return {
    wantsManual,
    setWantsManual,
    typed,
    forgetTyped,
    remember: (next: TypedProxy) => setTyped((last) => ({ ...last, ...next })),
  };
}
