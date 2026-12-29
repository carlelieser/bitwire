// The frame knows no step by name.

import { onMount, Show } from "solid-js";

import { Button, InlineAlert, Prose } from "../components";
import type { Connection } from "../engine/connection";
import { ConnectionBanner } from "../engine/ConnectionBanner";
import { withoutStop } from "../engine/errors";
import { message, sentence } from "../i18n";
import type { EngineSettingsStore } from "../settings/engine";
import type { Shell } from "../shell";
import { createWelcome, type Welcome } from "./createWelcome";
import type { WelcomeStepSpec } from "./step";
import "../settings/settings.css";
import "./welcome.css";

export interface WelcomeFlowProps {
  steps: readonly WelcomeStepSpec[];
  engine: EngineSettingsStore;
  shell: Shell;
  connection: Connection;
  onRestartEngine: () => void;
  /** The mark is fixed by a variable, a flag or the policy, so the flow never writes it. */
  isMarkFixed: () => boolean;
  /** Called once the flow has ended and its writes are done. */
  onFinish: () => void;
  /** Called with `true` as a write that ends the flow starts, and with `false` if it is refused. */
  onEnding: (isEnding: boolean) => void;
  /** **Open Bitwire anyway**, or **Keep current settings** on a re-run: the main window, with nothing written. */
  onLeave: () => void;
  /** The flow is run again from Settings: read when it draws, as it is the same flow after Start failed. */
  isAgain: () => boolean;
}

export function WelcomeFlow(props: WelcomeFlowProps) {
  const flow = createWelcome({ stepCount: () => props.steps.length, engine: props.engine, isMarkFixed: props.isMarkFixed, onFinish: props.onFinish, onEnding: props.onEnding, onLeave: props.onLeave });
  let root: HTMLDivElement | undefined;
  return (
    <div class="welcome" ref={root}>
      <ConnectionBanner connection={props.connection} onRestart={props.onRestartEngine} mainRegion={() => root?.querySelector<HTMLElement>(".welcome-title")} />
      <div class="welcome-body">
        <Show when={props.steps[flow.index()]} keyed>
          {(step) => <StepView step={step} flow={flow} shell={props.shell} isAgain={props.isAgain} />}
        </Show>
      </div>
    </div>
  );
}

/** Focus starts on the title so a screen reader hears the step with the progress. */
function StepView(props: { step: WelcomeStepSpec; flow: Welcome; shell: Shell; isAgain: () => boolean }) {
  let title: HTMLHeadingElement | undefined;
  onMount(() => title?.focus());
  return (
    <section class="welcome-step" aria-labelledby="welcome-title">
      <h1 id="welcome-title" class="welcome-title" tabindex="-1" aria-describedby="welcome-progress" ref={title}>
        {props.step.title()}
      </h1>
      <p id="welcome-progress" class="welcome-progress numeric">
        <Prose text={sentence("welcome-progress", { n: props.flow.index() + 1, total: props.flow.total() })} />
      </p>
      <props.step.Content settings={props.flow.settings} shell={props.shell} reportProblem={props.flow.reportProblem} unstage={props.flow.unstage} fieldRefusal={props.flow.fieldRefusal} clearFieldRefusal={props.flow.clearFieldRefusal} />
      <Show when={props.flow.error() !== undefined}>
        <Refused flow={props.flow} isAgain={props.isAgain} step={props.step} />
      </Show>
      <Buttons step={props.step} flow={props.flow} />
    </section>
  );
}

/** Stays while the write is retried, so focus stays on **Try again**; each refusal is a new alert so it is announced. */
function Refused(props: { flow: Welcome; isAgain: () => boolean; step: WelcomeStepSpec }) {
  return (
    <div class="welcome-refused">
      <Show when={props.flow.error()} keyed>
        {(refusal) =>
          refusal.isOutcomeUnknown ? (
            <InlineAlert severity="warning">
              <p>
                <Prose text={sentence("welcome-unknown-outcome", { step: props.step.name() })} />
              </p>
            </InlineAlert>
          ) : (
            <InlineAlert severity="danger">
              <p>
                <Prose
                  text={
                    refusal.setting === undefined
                      ? sentence("welcome-save-refused", { reason: withoutStop(refusal.text) })
                      : sentence("welcome-save-refused-named", { setting: refusal.setting, reason: withoutStop(refusal.text) })
                  }
                />
              </p>
              <p>{message(props.isAgain() ? "welcome-settings-unchanged" : "welcome-setup-returns")}</p>
            </InlineAlert>
          )
        }
      </Show>
      <div class="welcome-actions-end">
        <Button isBusy={props.flow.isBusy()} onClick={() => void props.flow.tryAgain()}>
          {message("welcome-try-again")}
        </Button>
        <Button disabled={props.flow.isBusy()} onClick={props.flow.openAnyway}>
          {message(props.isAgain() ? "welcome-keep-current" : "welcome-open-anyway")}
        </Button>
      </div>
    </div>
  );
}

function Buttons(props: { step: WelcomeStepSpec; flow: Welcome }) {
  const forward = () => (props.flow.isLast() ? message("welcome-done") : (props.step.forwardLabel?.() ?? message("welcome-continue")));
  return (
    <div class="welcome-actions">
      <Show when={!props.flow.isFirst()}>
        <Button disabled={props.flow.isBusy()} onClick={props.flow.back}>
          {message("welcome-back")}
        </Button>
      </Show>
      <div class="welcome-actions-end">
        <Button disabled={props.flow.isBusy()} onClick={() => void props.flow.skipSetup()}>
          {message("welcome-skip-setup")}
        </Button>
        <Show when={props.step.hasSkip}>
          <Button disabled={props.flow.isBusy()} onClick={() => void props.flow.skip()}>
            {message("welcome-skip")}
          </Button>
        </Show>
        <Button variant="primary" disabled={props.flow.isHeld()} isBusy={props.flow.isBusy()} onClick={() => void props.flow.next()}>
          {forward()}
        </Button>
      </div>
    </div>
  );
}
