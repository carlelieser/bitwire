// The speed limit form's state: what is typed, what the engine refused, and
// the call that sets the limit.

import { createEffect, createSignal, on } from "solid-js";

import { engineData, reasonOf } from "../engine/errors";
import { fieldsFor, readEntry, type RateUnit } from "./entry";
import { limitRefusal } from "./refusal";

/** Why the limit was not set: a value the engine refused belongs to the field, anything else to the form. */
export type Refusal = { kind: "field" | "form"; text: string };

export interface LimitFormDeps {
  /** The limit in effect; the form starts from it until something is typed. */
  initial: () => number | null | undefined;
  apply: (bytesPerSecond: number) => Promise<void>;
  onDone: () => void;
}

export function createLimitForm(deps: LimitFormDeps) {
  const [amount, setAmount] = createSignal("");
  const [unit, setUnit] = createSignal<RateUnit>("MB");
  const [refusal, setRefusal] = createSignal<Refusal>();
  const [isBusy, setBusy] = createSignal(false);
  let isTouched = false;
  createEffect(
    on(deps.initial, (initial) => {
      if (!isTouched && initial !== undefined) {
        const fields = fieldsFor(initial);
        setAmount(fields.amount);
        setUnit(fields.unit);
      }
    }),
  );
  const entry = () => readEntry(amount(), unit());
  const edit = (change: () => void) => {
    isTouched = true;
    setRefusal(undefined);
    change();
  };
  const submit = async () => {
    const wanted = entry();
    if (wanted.kind !== "rate" || isBusy()) {
      return;
    }
    setBusy(true);
    try {
      await deps.apply(wanted.bytesPerSecond);
      deps.onDone();
    } catch (error) {
      setRefusal({ kind: engineData(error)?.kind === "invalid_input" ? "field" : "form", text: limitRefusal(error) ?? reasonOf(error) });
    } finally {
      setBusy(false);
    }
  };
  return {
    amount,
    unit,
    entry,
    refusal,
    isBusy,
    /** Whether Set limit can be chosen. */
    canSubmit: () => entry().kind === "rate" && !isBusy(),
    setAmount: (text: string) => edit(() => setAmount(text)),
    setUnit: (next: RateUnit) => edit(() => setUnit(next)),
    submit,
  };
}

export type LimitForm = ReturnType<typeof createLimitForm>;
