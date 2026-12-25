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
  /** How far a button or arrow key moves the value; 1 unless given. */
  step?: number;
  disabled?: boolean;
  isInvalid: boolean;
  describedBy?: string;
  /** Arrow keys and buttons only change the text, as typing does, and Enter or leaving the field commits it; a button also puts the focus in the field. */
  isStepDeferred?: boolean;
  onInput: (text: string) => void;
  /** Enter, leaving the field, a button, or an arrow key (unless `isStepDeferred`). */
  onCommit: (text: string) => void;
  /** Leaving the field, when that is not the same as Enter; it commits when absent. */
  onLeave?: (text: string) => void;
  /** Esc in the field. */
  onCancel?: () => void;
}

/** A number, typed or stepped: one at a time unless `step` says otherwise. */
export function Stepper(props: StepperProps) {
  let field: HTMLInputElement | undefined;
  /** A press keeps the focus where it is, so a step never leaves the field and commits it. */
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
  /** Typed text not yet committed. */
  let isTyped = false;
  /** Whether text was typed when a press began: the field can blur before the click arrives. */
  let pressedWhileTyped: boolean | undefined;
  const beginPress = () => {
    pressedWhileTyped = isTyped;
  };
  /** Only when the field is still focused: a blur has already committed the text. */
  const commitTyped = () => {
    if (isTyped && field !== undefined) {
      isTyped = false;
      props.onCommit(field.value);
    }
  };
  /** A button click is a step like an arrow key; when steps wait for Enter, it puts the focus in the field, where leaving it saves. */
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
      <button type="button" class="bw-step" tabIndex={-1} aria-label={`Decrease ${props.label}`} disabled={props.disabled || props.value <= props.min} onPointerDown={beginPress} onMouseDown={keepFocus} onClick={() => press(-1)}>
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
      <button type="button" class="bw-step" tabIndex={-1} aria-label={`Increase ${props.label}`} disabled={props.disabled || props.value >= props.max} onPointerDown={beginPress} onMouseDown={keepFocus} onClick={() => press(1)}>
        <Plus size={14} stroke-width={1.75} aria-hidden={true} />
      </button>
    </div>
  );
}
