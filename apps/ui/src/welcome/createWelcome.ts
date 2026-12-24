// Where the welcome flow is, and what Continue, Done, Skip, Back and Skip
// setup do (P-75, P-102): a step's choices apply when it is left forward by
// Continue or Done, in one write with the mark that the flow is finished when
// it is the last. A mark the settings report as fixed is never written.

import { createSignal } from "solid-js";

import type { SettingsPatchParams } from "../engine/rpc.gen";
import type { EngineSettingsStore } from "../settings/engine";
import { WELCOME_VERSION } from "./gate";
import { createProblems } from "./problems";
import { createStagedSettings } from "./staged";
import { createStepWrite } from "./stepWrite";

export interface WelcomeOptions {
  stepCount: () => number;
  engine: EngineSettingsStore;
  /** The mark is fixed by a variable, a flag or the policy, so it is not written. */
  isMarkFixed: () => boolean;
  /** Called once the flow has ended and its writes are done, by whichever way. */
  onFinish: () => void;
  /** Called with `true` as a write that ends the flow starts, and with `false` if the engine refuses it. */
  onEnding: (isEnding: boolean) => void;
  /** **Open Bitwire anyway**: the main window, with nothing written. */
  onLeave: () => void;
}

const MARK: SettingsPatchParams = { "welcome.version": WELCOME_VERSION };

export function createWelcome(options: WelcomeOptions) {
  const staged = createStagedSettings(options.engine);
  const step = createStepWrite(options.engine, options.onEnding);
  const [index, setIndex] = createSignal(0);
  const problems = createProblems();
  const isLast = () => index() >= options.stepCount() - 1;
  const mark = (): SettingsPatchParams => (options.isMarkFixed() ? {} : MARK);
  const moveTo = (position: number) => {
    staged.discard();
    step.clearError();
    problems.clear();
    setIndex(position);
  };
  const finish = () => {
    staged.discard();
    options.onFinish();
  };
  const leave = (changes: () => SettingsPatchParams) => {
    const isEnding = isLast();
    return step.attempt(() => (isEnding ? { ...changes(), ...mark() } : changes()), isEnding, isEnding ? finish : () => moveTo(index() + 1));
  };
  return {
    index,
    total: options.stepCount,
    isFirst: () => index() === 0,
    isLast,
    isBusy: step.isBusy,
    error: step.error,
    isHeld: () => problems.isHeld() || step.fieldRefusal() !== undefined,
    fieldRefusal: step.fieldRefusal,
    clearFieldRefusal: step.clearFieldRefusal,
    settings: staged.store,
    reportProblem: problems.report,
    unstage: staged.unstage,
    next: () => leave(staged.pending),
    skip: () => leave(() => ({})),
    back: () => moveTo(index() - 1),
    skipSetup: () => step.attempt(mark, true, finish),
    tryAgain: step.tryAgain,
    openAnyway: options.onLeave,
  };
}

/** `openAnyway` leaves without writing; `next` is Continue or Done and applies the step's choices; `skip` and `back` apply none; `isHeld` is a control holding text that fails its check, or the folder the engine refused, so `next` waits; `settings` is what the step's controls read and write. */
export type Welcome = ReturnType<typeof createWelcome>;
