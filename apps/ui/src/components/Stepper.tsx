import { Minus, Plus } from "lucide-solid";

import { isComposingKey } from "./composition";
import { message } from "../i18n";

export interface StepperProps {
  id?: string;
  placeholder?: string;
  label: string;
  /** May not be a valid number yet. */
  text: string;
  /** The buttons and arrow keys count from it. */
  value: number;
  min: number;
  max: number;
  /** 1 unless given. */
  step?: number;
  disabled?: boolean;
  isInvalid: boolean;
  describedBy?: string;
  /** Steps only change the text, as typing does; Enter or leaving the field commits it. */
  isStepDeferred?: boolean;
  onInput: (text: string) => void;
  onCommit: (text: string) => void;
  /** Commits when absent. */
  onLeave?: (text: string) => void;
  onCancel?: () => void;
}

export function Stepper(props: StepperProps) {
  let field: HTMLInputElement | undefined;
  // Keeps the focus where it is, so a step never leaves the field and commits it.
  const keepFocus = (event: MouseEvent) => {
    beginPress();
    event.preventDefault();
  };
  const step = (by: number) => {
    const next = Number((props.value + by * (props.step ?? 1)).toPrecision(12));
    if (next >= props.min && next <= props.max) {
      (props.isStepDeferred === true ? props.onInput : props.onCommit)(String(next));
    }
  };
  let isTyped = false;
  // The field can blur before the click arrives.
  let pressedWhileTyped: boolean | undefined;
  const beginPress = () => {
    pressedWhileTyped = isTyped;
  };
  // Only when the field is still focused: a blur has already committed the text.
  const commitTyped = () => {
    if (isTyped && field !== undefined) {
      isTyped = false;
      props.onCommit(field.value);
    }
  };
  // When steps wait for Enter, a click puts the focus in the field, where leaving it saves.
  const press = (by: number) => {
    const wasTyped = pressedWhileTyped ?? isTyped;
    pressedWhileTyped = undefined;
    if (props.isStepDeferred !== true) {
      step(by);
    } else if (wasTyped) {
      commitTyped();
    } else {
      step(by);
      field?.focus();
    }
  };
  const onKeyDown = (event: KeyboardEvent & { currentTarget: HTMLInputElement }) => {
    if (isComposingKey(event)) {
      return;
    }
    if (event.key === "Enter") {
      isTyped = false;
      props.onCommit(event.currentTarget.value);
    } else if (event.key === "Escape" && props.onCancel !== undefined) {
      isTyped = false;
      props.onCancel();
    } else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      step(event.key === "ArrowUp" ? 1 : -1);
    }
  };
  return (
    <div class="bw-stepper">
      <button type="button" class="bw-step" tabIndex={-1} aria-label={message("components-decrease", { label: props.label })} disabled={props.disabled || props.value <= props.min} onPointerDown={beginPress} onMouseDown={keepFocus} onClick={() => press(-1)}>
        <Minus size={14} stroke-width={1.75} aria-hidden={true} />
      </button>
      <input
        ref={field}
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
        onInput={(event) => {
          isTyped = true;
          props.onInput(event.currentTarget.value);
        }}
        onBlur={(event) => {
          isTyped = false;
          (props.onLeave ?? props.onCommit)(event.currentTarget.value);
        }}
        onKeyDown={onKeyDown}
      />
      <button type="button" class="bw-step" tabIndex={-1} aria-label={message("components-increase", { label: props.label })} disabled={props.disabled || props.value >= props.max} onPointerDown={beginPress} onMouseDown={keepFocus} onClick={() => press(1)}>
        <Plus size={14} stroke-width={1.75} aria-hidden={true} />
      </button>
    </div>
  );
}
