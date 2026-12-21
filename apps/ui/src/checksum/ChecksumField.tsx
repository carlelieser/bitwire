// The Checksum field of the add dialog and the job editor (FEATURES §5
// "Add dialog", "Checksum"): the algorithm it recognizes, or why it does not.

import { createUniqueId, Show } from "solid-js";

import { FieldMessage } from "../components";
import { MALFORMED_TEXT, readChecksum } from "./text";
import "./checksum.css";

export interface ChecksumFieldProps {
  value: string;
  onInput: (text: string) => void;
  /** Why the engine refused the checksum, which the text alone does not tell. */
  refusal?: string | undefined;
  autofocus?: boolean;
}

function message(value: string, refusal: string | undefined): { severity: "info" | "danger"; text: string } | undefined {
  if (refusal !== undefined) {
    return { severity: "danger", text: refusal };
  }
  const read = readChecksum(value);
  if (read.kind === "malformed") {
    return { severity: "danger", text: MALFORMED_TEXT };
  }
  return read.kind === "recognized" ? { severity: "info", text: read.label } : undefined;
}

export function ChecksumField(props: ChecksumFieldProps) {
  const id = createUniqueId();
  const shown = () => message(props.value, props.refusal);
  return (
    <div class="bw-field">
      <label for={id}>Checksum</label>
      <input
        id={id}
        class="bw-input checksum-input"
        spellcheck={false}
        autocomplete="off"
        placeholder="Optional: algorithm:hex, or a bare hex digest"
        value={props.value}
        aria-invalid={shown()?.severity === "danger"}
        aria-describedby={shown() === undefined ? undefined : `${id}-message`}
        onInput={(event) => props.onInput(event.currentTarget.value)}
        autofocus={props.autofocus}
      />
      <Show when={shown()}>{(found) => <FieldMessage id={`${id}-message`} severity={found().severity} text={found().text} />}</Show>
    </div>
  );
}
