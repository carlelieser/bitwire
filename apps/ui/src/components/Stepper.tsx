import { Minus, Plus } from "lucide-solid";

import { isComposingKey } from "./composition";

export interface StepperProps {
  /** The field's id, for a visible label. */
  id?: string;
  placeholder?: string;
  label: string;
  /** What the field shows, which may not be a valid number yet. */
  text: string;
  /** The number in effect; the buttons and arrow keys count from it. */
  value: number;
  min: number;
  max: number;
  disabled?: boolean;
  isInvalid: boolean;
  describedBy?: string;
  onInput: (text: string) => void;
  /** Enter, leaving the field, a button, or an arrow key. */
  onCommit: (text: string) => void;
}

/** A whole number, typed or stepped one at a time. */
export function Stepper(props: StepperProps) {
  const step = (by: number) => {
    const next = props.value + by;
    if (next >= props.min && next <= props.max) {
      props.onCommit(String(next));
    }
  };
  const onKeyDown = (event: KeyboardEvent & { currentTarget: HTMLInputElement }) => {
    if (isComposingKey(event)) {
      return;
    }
    if (event.key === "Enter") {
      props.onCommit(event.currentTarget.value);
    } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      step(event.key === "ArrowUp" ? 1 : -1);
    }
  };
  return (
    <div class="bw-stepper">
      <button type="button" class="bw-step" tabIndex={-1} aria-label={`Decrease ${props.label}`} disabled={props.disabled || props.value <= props.min} onClick={() => step(-1)}>
        <Minus size={14} stroke-width={1.75} aria-hidden={true} />
      </button>
      <input
        class="bw-input numeric"
        type="text"
        inputmode="numeric"
        role="spinbutton"
        id={props.id}
        aria-label={props.id === undefined ? props.label : undefined}
        placeholder={props.placeholder}
        aria-valuemin={props.min}
        aria-valuemax={props.max}
        aria-valuenow={props.value}
        aria-invalid={props.isInvalid}
        aria-describedby={props.describedBy}
        disabled={props.disabled}
        value={props.text}
        onInput={(event) => props.onInput(event.currentTarget.value)}
        onBlur={(event) => props.onCommit(event.currentTarget.value)}
        onKeyDown={onKeyDown}
      />
      <button type="button" class="bw-step" tabIndex={-1} aria-label={`Increase ${props.label}`} disabled={props.disabled || props.value >= props.max} onClick={() => step(1)}>
        <Plus size={14} stroke-width={1.75} aria-hidden={true} />
      </button>
    </div>
  );
}
