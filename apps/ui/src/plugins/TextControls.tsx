// Controls for plugin fields that hold one value (FEATURES §5 "Plugins").

import { createSignal, Show } from "solid-js";

import { Button, FieldMessage, PluginText, Stepper, Switch } from "../components";
import { createFolderPick } from "../folderPick";
import { SecretInput } from "../request/SecretInput";
import type { ControlProps } from "./PluginField";
import { TEXT_BOUNDS } from "./text";

const textOf = (value: unknown) => (typeof value === "string" ? value : "");

/** `string` and `url`: one line. */
export function TextControl(props: ControlProps) {
  return (
    <input
      id={props.inputId}
      class="bw-input"
      type="text"
      inputmode={props.field.type === "url" ? "url" : undefined}
      spellcheck={false}
      maxLength={TEXT_BOUNDS.input}
      placeholder={props.field.placeholder}
      disabled={props.isDisabled}
      aria-invalid={props.isInvalid}
      aria-required={props.field.isRequired}
      aria-describedby={props.describedBy}
      value={textOf(props.value)}
      onInput={(event) => props.onChange(event.currentTarget.value)}
    />
  );
}

/** `text`: several lines. */
export function TextAreaControl(props: ControlProps) {
  return (
    <textarea
      id={props.inputId}
      class="bw-input plugin-textarea"
      rows={4}
      maxLength={TEXT_BOUNDS.input}
      placeholder={props.field.placeholder}
      disabled={props.isDisabled}
      aria-invalid={props.isInvalid}
      aria-required={props.field.isRequired}
      aria-describedby={props.describedBy}
      value={textOf(props.value)}
      onInput={(event) => props.onChange(event.currentTarget.value)}
    />
  );
}

/** Bounds a stepper takes when the field gives none. */
const UNBOUNDED = 1e12;

/** `number`: a stepper within `min` and `max`; text that is not a number yet is kept, and checked as such. */
export function NumberControl(props: ControlProps) {
  const field = () => (props.field.type === "number" ? props.field : undefined);
  const [text, setText] = createSignal(typeof props.value === "number" ? String(props.value) : textOf(props.value));
  const take = (typed: string) => {
    setText(typed);
    const parsed = typed.trim() === "" ? undefined : Number(typed.trim());
    props.onChange(parsed === undefined || Number.isFinite(parsed) ? parsed : typed);
  };
  return (
    <Stepper
      id={props.inputId}
      label={props.field.label}
      placeholder={props.field.placeholder}
      text={text()}
      value={typeof props.value === "number" ? props.value : (field()?.min ?? 0)}
      min={field()?.min ?? -UNBOUNDED}
      max={field()?.max ?? UNBOUNDED}
      {...(field()?.step === undefined ? {} : { step: field()?.step })}
      disabled={props.isDisabled}
      isInvalid={props.isInvalid}
      describedBy={props.describedBy}
      onInput={take}
      onCommit={take}
    />
  );
}

/** `bool`: a switch beside its label. */
export function BoolControl(props: ControlProps) {
  return (
    <div class="plugin-switch">
      <span class="plugin-switch-label">
        <PluginText text={props.field.label} />
      </span>
      <Switch label={props.field.label} isOn={props.value === true} disabled={props.isDisabled} describedBy={props.describedBy} isInvalid={props.isInvalid} onChange={props.onChange} />
    </div>
  );
}

/** `secret`: masked; one the engine holds reads "Saved", and typing replaces it. */
export function SecretControl(props: ControlProps) {
  return (
    <SecretInput
      id={props.inputId}
      label={props.field.label}
      value={textOf(props.value)}
      isInvalid={props.isInvalid}
      describedBy={props.describedBy}
      placeholder={props.isSaved ? "Saved" : props.field.placeholder}
      autocomplete="new-password"
      onInput={props.onChange}
    />
  );
}

/** `path`: a folder, typed or chosen; the choice is the `files.fs` grant (PLUGINS §4). A chosen folder whose path isn't valid text is said under the control, which keeps its value (P-146). */
export function PathControl(props: ControlProps) {
  const pick = createFolderPick("plugins-folder-not-unicode");
  const choose = async () => {
    const picker = props.chooseFolder;
    await (picker === undefined ? undefined : pick.choose(picker, textOf(props.value), props.onChange));
  };
  const pickId = () => `${props.inputId}-pick`;
  const describedBy = () => [props.describedBy, pick.problem() === undefined ? undefined : pickId()].filter((id) => id !== undefined).join(" ") || undefined;
  return (
    <>
      <div class="plugin-path">
        <input id={props.inputId} class="bw-input" spellcheck={false} disabled={props.isDisabled} aria-invalid={props.isInvalid || pick.problem() !== undefined} aria-describedby={describedBy()} value={textOf(props.value)} onInput={(event) => (pick.clear(), props.onChange(event.currentTarget.value))} />
        <Button disabled={props.isDisabled || props.chooseFolder === undefined} label={`Choose a folder for ${props.field.label}`} onClick={() => void choose()}>
          Choose…
        </Button>
      </div>
      <Show when={pick.problem()}>{(text) => <FieldMessage id={pickId()} severity="danger" text={text()} />}</Show>
    </>
  );
}

/** `button`: runs its action with the form's values; busy while it runs. */
export function ButtonControl(props: ControlProps) {
  return (
    <span class="plugin-button">
      <Button disabled={props.isDisabled} isBusy={props.isBusy} describedBy={props.describedBy} onClick={props.onPress}>
        <PluginText text={props.field.label} />
      </Button>
    </span>
  );
}
