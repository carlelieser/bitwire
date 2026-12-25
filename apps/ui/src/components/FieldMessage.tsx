import { Show } from "solid-js";

import type { Words } from "../i18n";
import { Prose } from "./Prose";

export interface FieldMessageProps {
  id: string;
  severity: "info" | "warning" | "danger";
  text: Words;
}

/** A change of severity makes a new element so a screen reader reads it again. */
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
