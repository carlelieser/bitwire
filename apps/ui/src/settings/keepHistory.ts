// What changing **Keep history** does: a value that would remove no download
// is set at once, any other asks first, from `history.countExpired`, and a
// value the engine refuses stays in the field with the reason.

import { createEffect, createMemo, createSignal, on } from "solid-js";

import { reasonOf } from "../engine/errors";
import type { EngineApi } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import type { EngineSettingsStore, Outcome } from "./engine";
import { type KeepUnit, keptOf, keptValue, RETENTION_KEY, retentionRefusal } from "./retention";
import { removalOf, type Removal } from "./removal";

/** A change waiting for the person's answer. */
export interface Asked {
  value: string;
  removal: Removal;
}

export function createKeepHistory(engine: EngineSettingsStore, api: Pick<EngineApi, "historyCountExpired">, scheduler: Scheduler) {
  const [picked, setPicked] = createSignal<KeepUnit>();
  const [typed, setTyped] = createSignal<string>();
  const [problem, setProblem] = createSignal<string>();
  const [asked, setAsked] = createSignal<Asked>();
  const [askedProblem, setAskedProblem] = createSignal<string>();
  const [isConfirming, setConfirming] = createSignal(false);
  let isBusy = false;
  let isAsking = false;
  const value = createMemo(() => engine.view()?.[RETENTION_KEY] ?? "forever");
  const kept = () => keptOf(value());
  const clear = () => {
    setPicked(undefined);
    setTyped(undefined);
    setProblem(undefined);
    setAsked(undefined);
  };
  createEffect(on([value, engine.resets], clear, { defer: true }));
  const apply = async (next: string): Outcome => {
    const refusal = await engine.patch({ [RETENTION_KEY]: next });
    if (refusal === undefined) {
      clear();
    }
    return refusal;
  };
  const decide = async (next: string): Outcome => {
    if (next === "forever") {
      return apply(next);
    }
    try {
      const removal = removalOf(await api.historyCountExpired({ retention: next }));
      if (removal === undefined) {
        return apply(next);
      }
      // Enter committed the number, and its keypress would still press the dialog's focused safe button if the dialog opened now.
      isAsking = true;
      scheduler.after(0, () => {
        isAsking = false;
        isBusy = false;
        setAskedProblem(undefined);
        setAsked({ value: next, removal });
      });
      return undefined;
    } catch (error) {
      return retentionRefusal(error) ?? reasonOf(error);
    }
  };
  const request = async (next: string) => {
    if (isBusy || asked() !== undefined) {
      return;
    }
    isBusy = true;
    const refusal = await decide(next);
    // A question still to open keeps the guard, so a blur before it opens cannot ask a second time.
    isBusy = isAsking;
    setProblem(refusal);
  };
  return {
    unit: () => picked() ?? kept().unit,
    text: () => typed() ?? kept().count,
    problem,
    asked,
    /** Why the answered question's change was not made, shown in its dialog. */
    askedProblem,
    isConfirming,
    edit: setTyped,
    /** A number committed: sent when it is a change and not just left as it stands. */
    commit: (text: string) => {
      const unit = picked() ?? kept().unit;
      const next = keptValue(unit, text);
      // The field is left for the open question, which is not a new value to settle.
      if (unit === "forever" || text.trim() === "" || asked() !== undefined) {
        return;
      }
      setTyped(text);
      void (next === value() ? clear() : request(next));
    },
    /** A unit chosen: applied at once when a number is there to go with it; otherwise it waits for one, which this says by returning `true`. */
    choose: (unit: KeepUnit): boolean => {
      setProblem(undefined);
      if (unit === "forever" || kept().count !== "") {
        void request(keptValue(unit, kept().count));
        return false;
      }
      setPicked(unit);
      setTyped("");
      return true;
    },
    /** The safe button, Esc, or any other way of closing the question; it does nothing while a confirmed change is under way, which closing would not stop. */
    keep: () => {
      if (!isConfirming()) {
        clear();
      }
    },
    /** Sent while the question stays open: it closes when the engine has taken the value, and shows the refusal when not. */
    confirm: async (next: string) => {
      // Cleared as the retry starts, so the old refusal is not shown while it runs and a repeated one is a new alert.
      setAskedProblem(undefined);
      setConfirming(true);
      const refusal = await apply(next);
      setConfirming(false);
      setAskedProblem(refusal);
    },
  };
}

export type KeepHistory = ReturnType<typeof createKeepHistory>;
