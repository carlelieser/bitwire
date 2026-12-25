// One plugin field drawn with the app's own controls (FEATURES §5
// "Plugins"): its label, its control, its description, and what is wrong
// with its value, tied together for screen readers. Plugin text is text.

import { type Component, Show } from "solid-js";
import { Dynamic } from "solid-js/web";

import { FieldMessage, PluginText } from "../components";
import type { FolderPicker } from "../shell";
import { ChoiceControl, MultiChoiceControl } from "./ChoiceControls";
import { ListControl, MapControl } from "./ListControls";
import type { OptionsState } from "./options";
import type { Field, FieldType, FieldValue } from "./schema";
import { BoolControl, ButtonControl, NumberControl, PathControl, SecretControl, TextAreaControl, TextControl } from "./TextControls";

// The secret field's and icon buttons' styles come with the controls they style.
import "../add/add.css";
import "../request/request.css";
import "./plugins.css";

export interface ControlProps {
  field: Field;
  value: FieldValue;
  /** The control's id, which the label names. */
  inputId: string;
  describedBy: string | undefined;
  isInvalid: boolean;
  isDisabled: boolean;
  /** A secret the engine holds. */
  isSaved: boolean;
  /** A `button` whose action is under way. */
  isBusy: boolean;
  /** An option source's choices. */
  options: OptionsState | undefined;
  onChange: (value: FieldValue) => void;
  onRetry: () => void;
  onPress: () => void;
  chooseFolder: FolderPicker | undefined;
}

const CONTROLS: Readonly<Record<FieldType, Component<ControlProps>>> = {
  string: TextControl,
  url: TextControl,
  text: TextAreaControl,
  number: NumberControl,
  bool: BoolControl,
  select: ChoiceControl,
  multiselect: MultiChoiceControl,
  list: ListControl,
  map: MapControl,
  secret: SecretControl,
  path: PathControl,
  button: ButtonControl,
  info: () => null,
};

/** Controls that name themselves, or are a group of their own, so the field has no `<label>`. */
const SELF_LABELLED: ReadonlySet<FieldType> = new Set(["bool", "button", "info", "multiselect", "list", "map"]);

export interface PluginFieldProps extends Omit<ControlProps, "describedBy" | "isInvalid"> {
  /** What is wrong with the value: the engine's refusal or the client's own check. */
  message: string | undefined;
  /** Something to know about the value that is not wrong with it; a message shows instead. */
  note?: string | undefined;
}

export function PluginField(props: PluginFieldProps) {
  const hintId = () => `${props.inputId}-hint`;
  const messageId = () => `${props.inputId}-message`;
  const note = () => (props.message === undefined ? props.note : undefined);
  const below = () => (props.message !== undefined ? messageId() : note() === undefined ? undefined : `${props.inputId}-note`);
  const describedBy = () => [props.field.description === undefined ? undefined : hintId(), below()].filter((id) => id !== undefined).join(" ") || undefined;
  return (
    <div class="bw-field plugin-field" data-type={props.field.type}>
      <Show when={!SELF_LABELLED.has(props.field.type)}>
        <label for={props.inputId}>
          <PluginText text={props.field.label} />
        </label>
      </Show>
      <Show when={props.field.type === "info"}>
        <p class="plugin-info">
          <PluginText text={props.field.label} />
        </p>
      </Show>
      <Dynamic component={CONTROLS[props.field.type]} {...props} describedBy={describedBy()} isInvalid={props.message !== undefined} />
      <Show when={props.field.description}>
        {(text) => (
          <p id={hintId()} class="bw-field-message plugin-hint">
            <PluginText text={text()} />
          </p>
        )}
      </Show>
      <Show when={props.message}>{(text) => <FieldMessage id={messageId()} severity="danger" text={text()} />}</Show>
      <Show when={note()}>{(text) => <FieldMessage id={`${props.inputId}-note`} severity="info" text={text()} />}</Show>
    </div>
  );
}
