// The welcome flow's frame (FEATURES F-5.1): progress, the step, and the
// buttons. It knows no step by name.

import { onMount, Show } from "solid-js";

import { Button, InlineAlert } from "../components";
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
  /** Called once the flow is finished or skipped and its mark is written. */
  onFinish: () => void;
}

export function WelcomeFlow(props: WelcomeFlowProps) {
  const flow = createWelcome({ stepCount: () => props.steps.length, engine: props.engine, onFinish: props.onFinish });
  return (
    <div class="welcome">
      <Show when={props.steps[flow.index()]} keyed>
        {(step) => <StepView step={step} flow={flow} shell={props.shell} total={props.steps.length} />}
      </Show>
    </div>
  );
}

/** A step is a new element, so focus starts on its title and a screen reader hears it with the progress. */
function StepView(props: { step: WelcomeStepSpec; flow: Welcome; shell: Shell; total: number }) {
  let title: HTMLHeadingElement | undefined;
  onMount(() => title?.focus());
  return (
    <section class="welcome-step" aria-labelledby="welcome-title">
      <p id="welcome-progress" class="welcome-progress">
        Step <span class="numeric">{props.flow.index() + 1}</span> of <span class="numeric">{props.total}</span>
      </p>
      <h1 id="welcome-title" class="welcome-title" tabindex="-1" aria-describedby="welcome-progress" ref={title}>
        {props.step.title}
      </h1>
      <props.step.Content settings={props.flow.settings} shell={props.shell} />
      <Show when={props.flow.error()}>{(reason) => <InlineAlert severity="danger">{reason()}</InlineAlert>}</Show>
      <Buttons step={props.step} flow={props.flow} />
    </section>
  );
}

function Buttons(props: { step: WelcomeStepSpec; flow: Welcome }) {
  const forward = () => (props.flow.isLast() ? "Done" : (props.step.forwardLabel ?? "Continue"));
  return (
    <div class="welcome-actions">
      <Show when={!props.flow.isFirst()}>
        <Button disabled={props.flow.isBusy()} onClick={props.flow.back}>
          Back
        </Button>
      </Show>
      <div class="welcome-actions-end">
        <Button disabled={props.flow.isBusy()} onClick={() => void props.flow.skipSetup()}>
          Skip setup
        </Button>
        <Show when={props.step.hasSkip}>
          <Button disabled={props.flow.isBusy()} onClick={() => void props.flow.skip()}>
            Skip
          </Button>
        </Show>
        <Button variant="primary" isBusy={props.flow.isBusy()} onClick={() => void props.flow.next()}>
          {forward()}
        </Button>
      </div>
    </div>
  );
}
