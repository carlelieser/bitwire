// A setting that is a length of time: a whole number and a unit.

import { createEffect, on } from "solid-js";

import { Select, Stepper } from "../components";
import { createDraft } from "./draft";
import { boundsIn, checkDuration, type DurationKey, splitDuration, type TimeUnit, unitsFor } from "./durations";
import type { EngineSettingsStore } from "./engine";
import { Row } from "./Row";
import { countShown } from "./values";

export function DurationSetting(props: { engine: EngineSettingsStore; setting: DurationKey; label: string }) {
  const current = () => props.engine.view()?.[props.setting] ?? "";
  const draft = createDraft({
    current,
    check: (text) => checkDuration(props.setting, text, props.engine.view()),
    send: (value) => props.engine.patch({ [props.setting]: value }),
  });
  createEffect(on(props.engine.resets, draft.clear, { defer: true }));
  const inEffect = () => splitDuration(current());
  const shown = () => splitDuration(draft.text(), inEffect().unit);
  const bounds = () => boundsIn(props.setting, shown().unit);
  const withUnit = (amount: string, unit: TimeUnit = shown().unit) => `${amount.trim()}${unit}`;
  const isDisabled = () => !props.engine.isEditable(props.setting);
  const messageId = `${props.setting}-message`;
  return (
    <Row label={props.label} messageId={messageId} problem={draft.problem()} fixedBy={props.engine.fixedBy(props.setting)}>
      <div class="setting-duration">
        <Stepper
          label={props.label}
          text={shown().amount}
          value={countShown(shown().amount, shown().unit === inEffect().unit ? Number(inEffect().amount) : bounds().min, bounds().min, bounds().max)}
          min={bounds().min}
          max={bounds().max}
          disabled={isDisabled()}
          isInvalid={draft.problem() !== undefined}
          describedBy={draft.problem() === undefined ? undefined : messageId}
          isStepDeferred={true}
          onInput={(amount) => draft.edit(withUnit(amount))}
          onCommit={(amount) => void draft.commit(withUnit(amount))}
          onLeave={(amount) => void draft.leave(withUnit(amount))}
          onCancel={draft.clear}
        />
        <Select<TimeUnit>
          label={`${props.label}, unit`}
          value={shown().unit}
          options={unitsFor(props.setting, shown().unit)}
          disabled={isDisabled()}
          onChange={(unit) => void draft.commit(withUnit(shown().amount, unit))}
        />
      </div>
    </Row>
  );
}
