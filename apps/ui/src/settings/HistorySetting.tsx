// **Keep history** (FEATURES §5 "Settings", Downloads): forever, a number of
// days, or a number of downloads, over `history.retention`.

import { Show } from "solid-js";

import { ConfirmDialog, Select, Stepper } from "../components";
import type { EngineApi } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import type { EngineSettingsStore } from "./engine";
import { createKeepHistory, type KeepHistory } from "./keepHistory";
import { removalBody, removalTitle } from "./removal";
import { KEEP_BOUNDS, KEEP_CHOICES, type KeepUnit, RETENTION_KEY } from "./retention";
import { Row } from "./Row";

/** Moves to the number once a unit that needs one is chosen, after the list has given the focus back. */
function focusCount(row: HTMLElement | undefined, scheduler: Scheduler): void {
  scheduler.after(0, () => row?.querySelector("input")?.focus());
}

function Count(props: { history: KeepHistory; unit: Exclude<KeepUnit, "forever">; isEditable: boolean; describedBy: string | undefined; onCancel: () => void }) {
  const bounds = () => KEEP_BOUNDS[props.unit];
  const number = () => {
    const count = Number(props.history.text());
    return Number.isInteger(count) && count >= bounds().min ? count : bounds().min;
  };
  return (
    <Stepper
      label={bounds().label}
      text={props.history.text()}
      value={number()}
      min={bounds().min}
      max={bounds().max}
      disabled={!props.isEditable}
      isInvalid={props.describedBy !== undefined}
      describedBy={props.describedBy}
      isStepDeferred={true}
      onInput={props.history.edit}
      onCommit={props.history.commit}
      onCancel={props.onCancel}
    />
  );
}

export function HistorySetting(props: { engine: EngineSettingsStore; api: Pick<EngineApi, "historyCountExpired">; label: string; scheduler: Scheduler }) {
  const history = createKeepHistory(props.engine, props.api, props.scheduler);
  const messageId = `${RETENTION_KEY}-message`;
  const describedBy = () => (history.problem() === undefined ? undefined : messageId);
  const isEditable = () => props.engine.isEditable(RETENTION_KEY);
  let controls: HTMLDivElement | undefined;
  const choose = (unit: KeepUnit) => {
    if (history.choose(unit)) {
      focusCount(controls, props.scheduler);
    }
  };
  const field = () => controls?.querySelector("input");
  const select = () => controls?.querySelector("button");
  /** Esc: the saved value comes back, and with it Forever when no number was entered, which takes the field away; the focus goes to the select then. */
  const cancel = () => {
    history.keep();
    if (field() === null) {
      select()?.focus();
    }
  };
  return (
    <Row label={props.label} messageId={messageId} problem={history.problem()} fixedBy={props.engine.fixedBy(RETENTION_KEY)}>
      <div class="setting-keep" ref={controls}>
        <Select<KeepUnit> label={props.label} value={history.unit()} options={KEEP_CHOICES} disabled={!isEditable()} describedBy={describedBy()} invalid={describedBy() !== undefined} onChange={choose} />
        <Show when={history.unit() !== "forever" && history.unit()} keyed>
          {(unit) => <Count history={history} unit={unit as Exclude<KeepUnit, "forever">} isEditable={isEditable()} describedBy={describedBy()} onCancel={cancel} />}
        </Show>
      </div>
      <Show when={history.asked()} keyed>
        {(asked) => (
          <ConfirmDialog
            title={removalTitle(asked.value)}
            body={removalBody(asked.removal)}
            keep="Keep current setting"
            confirm="Remove from history"
            isHeld={true}
            isProblemAtTop={true}
            isKeepOff={history.isConfirming()}
            isFocusReturned={true}
            opener={() => field() ?? select()}
            isBusy={history.isConfirming()}
            problem={history.askedProblem()}
            onClose={history.keep}
            onConfirm={() => void history.confirm(asked.value)}
          />
        )}
      </Show>
    </Row>
  );
}
