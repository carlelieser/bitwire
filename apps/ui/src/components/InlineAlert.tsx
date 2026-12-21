import type { JSX } from "solid-js";

export interface InlineAlertProps {
  severity: "info" | "warning" | "danger";
  children: JSX.Element;
  /** At most one (DESIGN §4.3). */
  action?: { label: string; onClick: () => void; isDisabled?: boolean };
}

/** A message about the surface it sits in; errors interrupt, others wait. */
export function InlineAlert(props: InlineAlertProps) {
  return (
    <div class="bw-inline-alert" data-severity={props.severity} role={props.severity === "danger" ? "alert" : "status"}>
      <div class="bw-inline-alert-message">{props.children}</div>
      {props.action === undefined ? null : (
        <button type="button" class="bw-link-button" disabled={props.action.isDisabled} onClick={() => props.action?.onClick()}>
          {props.action.label}
        </button>
      )}
    </div>
  );
}
