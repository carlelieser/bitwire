import { Show } from "solid-js";

import type { Words } from "../i18n";
import { Prose } from "./Prose";

export interface FieldMessageProps {
  /** Referenced by the field's `aria-describedby`. */
  id: string;
  severity: "info" | "warning" | "danger";
  text: Words;
}

/** A hint is plain; a problem is an alert, read when it appears and each time its words change, and a change of severity makes a new element so it is read then too. */
export function FieldMessage(props: FieldMessageProps) {
  return (
    <Show
      when={props.severity === "danger"}
      fallback={
        <p id={props.id} class="bw-field-message" data-severity={props.severity}>
          <Prose text={props.text} />
        </p>
      }
    >
      <p id={props.id} class="bw-field-message" data-severity={props.severity} role="alert">
        <Prose text={props.text} />
      </p>
    </Show>
  );
}
