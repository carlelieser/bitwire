// The Checksum field of the add dialog and the job editor (FEATURES §5
// "Add dialog", "Checksum"): the algorithm it recognizes, or why it does not.

import { createUniqueId, type JSX, Show } from "solid-js";

import { FieldMessage } from "../components";
import { message } from "../i18n";
import { readChecksum } from "./text";
import "./checksum.css";

export interface ChecksumFieldProps {
  value: string;
  onInput: (text: string) => void;
  /** Why the engine refused the checksum, which the text alone does not tell. */
  refusal?: string | undefined;
  autofocus?: boolean;
  /** A quiet line when nothing else is said. */
  hint?: string | undefined;
  /** Says where a recognized checksum came from, in place of its algorithm alone. */
  origin?: string | undefined;
  action?: JSX.Element;
  /** Receives the input, for a caller that moves focus to it. */
  inputRef?: (input: HTMLInputElement) => void;
}

function fieldMessage(props: ChecksumFieldProps): { severity: "info" | "danger"; text: string } | undefined {
  if (props.refusal !== undefined) {
    return { severity: "danger", text: props.refusal };
  }
  const read = readChecksum(props.value);
  if (read.kind === "malformed") {
    return { severity: "danger", text: message("checksum-malformed") };
  }
  if (props.hint !== undefined) {
    return { severity: "info", text: props.hint };
  }
  return read.kind === "recognized" ? { severity: "info", text: props.origin ?? read.label } : undefined;
}

export function ChecksumField(props: ChecksumFieldProps) {
  const id = createUniqueId();
  const shown = () => fieldMessage(props);
  return (
    <div class="bw-field">
      <label for={id}>{message("checksum-label")}</label>
      <div class="checksum-row">
        <input
          ref={(input) => props.inputRef?.(input)}
          id={id}
          class="bw-input checksum-input"
          spellcheck={false}
          autocomplete="off"
          placeholder={message("checksum-placeholder")}
          value={props.value}
          aria-invalid={shown()?.severity === "danger"}
          aria-describedby={shown() === undefined ? undefined : `${id}-message`}
          onInput={(event) => props.onInput(event.currentTarget.value)}
          autofocus={props.autofocus}
        />
        {props.action}
      </div>
      <Show when={shown()}>{(found) => <FieldMessage id={`${id}-message`} severity={found().severity} text={found().text} />}</Show>
    </div>
  );
}
