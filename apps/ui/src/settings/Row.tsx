import { type JSX, Show } from "solid-js";

import { FieldMessage } from "../components";

export interface RowProps {
  label: string;
  /** Names the message, for the control's `aria-describedby`. */
  messageId: string;
  /** Why the last change was not made. */
  problem?: string;
  /** How the last action went. */
  note?: string;
  children: JSX.Element;
}

/** One setting: its label, its control, and what went wrong under it. */
export function Row(props: RowProps) {
  return (
    <div class="setting">
      <span class="setting-label">{props.label}</span>
      <div class="setting-control">
        {props.children}
        <Show when={props.problem ?? props.note}>{(text) => <FieldMessage id={props.messageId} severity={props.problem === undefined ? "info" : "danger"} text={text()} />}</Show>
      </div>
    </div>
  );
}
