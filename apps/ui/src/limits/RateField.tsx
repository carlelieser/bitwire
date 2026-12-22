// A speed limit: a switch, a number, and KB/s or MB/s (FEATURES §5).

import { Select, Switch } from "../components";
import { isComposingKey } from "../components/composition";
import "./rate.css";
import { RATE_UNITS, type RateDraft, type RateUnit, settled, withSwitch, withUnit } from "./rateDraft";

export interface RateFieldProps {
  /** Ids the visible label's `for` and the message's `aria-describedby`. */
  id: string;
  /** The accessible name of the group and the switch; the number and the unit extend it. */
  label: string;
  draft: RateDraft;
  disabled?: boolean;
  isInvalid: boolean;
  /** The message under the field: the group carries it too, so it is read from the switch. */
  describedBy?: string;
  /** The text under the field changed, but the person may still be typing. */
  onEdit: (draft: RateDraft) => void;
  /** The switch or unit changed, or Enter or leaving the number: the value is meant. */
  onCommit: (draft: RateDraft) => void;
}

export function RateField(props: RateFieldProps) {
  const isDisabled = () => props.disabled === true;
  const commit = (draft: RateDraft) => props.onCommit(settled(draft));
  return (
    <div class="rate-field" role="group" aria-label={props.label} aria-describedby={props.describedBy}>
      <Switch label={props.label} isOn={props.draft.isOn} disabled={isDisabled()} onChange={(isOn) => commit(withSwitch(props.draft, isOn))} />
      <input
        id={props.id}
        class="bw-input numeric rate-amount"
        type="text"
        inputmode="decimal"
        spellcheck={false}
        aria-label={`${props.label}, amount`}
        aria-invalid={props.isInvalid}
        aria-describedby={props.describedBy}
        disabled={isDisabled() || !props.draft.isOn}
        value={props.draft.amount}
        onInput={(event) => props.onEdit({ ...props.draft, amount: event.currentTarget.value })}
        onBlur={(event) => commit({ ...props.draft, amount: event.currentTarget.value })}
        onKeyDown={(event) => event.key === "Enter" && !isComposingKey(event) && commit({ ...props.draft, amount: event.currentTarget.value })}
      />
      <Select<RateUnit>
        label={`${props.label}, unit`}
        value={props.draft.unit}
        options={[...RATE_UNITS]}
        disabled={isDisabled() || !props.draft.isOn}
        onChange={(unit) => commit(withUnit(props.draft, unit))}
      />
    </div>
  );
}
