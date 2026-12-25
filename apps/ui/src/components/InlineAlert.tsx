import type { JSX } from "solid-js";

import type { Words } from "../i18n";
import { Prose } from "./Prose";

export interface InlineAlertProps {
  severity: "info" | "warning" | "danger";
  children: JSX.Element;
  /** At most one (DESIGN §4.3). */
  action?: { label: Words; onClick: () => void; isDisabled?: boolean; /** Its work is under way: it says so and takes no second press, and keeps the focus. */ isBusy?: boolean };
}

/** A message about the surface it sits in; errors interrupt, others wait. */
export function InlineAlert(props: InlineAlertProps) {
  const press = () => {
    if (props.action?.isBusy !== true) {
      props.action?.onClick();
    }
  };
  return (
    <div class="bw-inline-alert" data-severity={props.severity} role={props.severity === "danger" ? "alert" : "status"}>
      <div class="bw-inline-alert-message">{props.children}</div>
      {props.action === undefined ? null : (
        <button
          type="button"
          class="bw-link-button"
          disabled={props.action.isDisabled}
          aria-busy={props.action.isBusy}
          aria-disabled={props.action.isBusy}
          onClick={press}
        >
          <Prose text={props.action.label} />
        </button>
      )}
    </div>
  );
}
