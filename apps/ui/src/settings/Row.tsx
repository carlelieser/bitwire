import { type JSX, Show } from "solid-js";

import { FieldMessage } from "../components";
import { isSupersededProblem, isUnknownProblem, type Problem, problemText } from "../engine/errors";
import { joinWords, message as format, type Words } from "../i18n";

export interface RowProps {
  label: string;
  /** Names the message, for the control's `aria-describedby`. */
  messageId: string;
  /** Why the last change was not made. */
  problem?: Problem;
  /** Something the person should know that stops the setting from working, such as a system block. */
  warning?: string;
  /** How the last action went. */
  note?: Words;
  /** Which variable or flag fixes the value, so the control cannot change it. */
  fixedBy?: string;
  /** A row whose control is an action, not a setting, says of a change the engine may or may not have made only that it can't tell. */
  isAction?: boolean;
  children: JSX.Element;
}

/** One setting: its label, its control, and what went wrong under it. */
export function Row(props: RowProps) {
  return (
    <div class="setting">
      <span class="setting-label">{props.label}</span>
      <div class="setting-control">
        {props.children}
        <Show when={message(props)}>{(shown) => <FieldMessage id={props.messageId} severity={shown().severity} text={shown().text} />}</Show>
      </div>
    </div>
  );
}

/** The one message a row shows: a problem first, then a warning, then a note and what fixes the value. A change the engine may or may not have saved is a warning that names the row (P-122). */
function message(props: RowProps): { severity: "info" | "warning" | "danger"; text: Words } | undefined {
  if (props.problem !== undefined && isUnknownProblem(props.problem)) {
    return { severity: "warning", text: props.isAction === true ? problemText(props.problem) : format("settings-unknown-outcome", { setting: props.label }) };
  }
  if (props.problem !== undefined) {
    return { severity: isSupersededProblem(props.problem) ? "info" : "danger", text: problemText(props.problem) };
  }
  if (props.warning !== undefined) {
    return { severity: "warning", text: props.warning };
  }
  const parts = [props.note, props.fixedBy].filter((part): part is Words => part !== undefined && part !== "");
  return parts.length === 0 ? undefined : { severity: "info", text: joinWords(...parts) };
}
