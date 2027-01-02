import { createSignal, onMount, type JSX } from "solid-js";

import type { Words } from "../i18n";
import { Prose } from "./Prose";

export interface InlineAlertProps {
  severity: "info" | "warning" | "danger";
  children: JSX.Element;
  /** At most one (DESIGN §4.3). */
  action?: { label: Words; onClick: () => void; isDisabled?: boolean; isBusy?: boolean };
}

/** Errors interrupt a screen reader; others wait. Content is filled only after mount, so a live region inserted already filled still announces. */
export function InlineAlert(props: InlineAlertProps) {
  const [isMounted, setIsMounted] = createSignal(false);
  onMount(() => setIsMounted(true));
  const press = () => {
    if (props.action?.isBusy !== true) {
      props.action?.onClick();
    }
  };
  return (
    <div class="bw-inline-alert" data-severity={props.severity} role={props.severity === "danger" ? "alert" : "status"}>
      {isMounted() && (
        <>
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
        </>
      )}
    </div>
  );
}
