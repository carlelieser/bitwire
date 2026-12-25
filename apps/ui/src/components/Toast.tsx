import { Prose } from "./Prose";
import { type ToastSpec, type HoldReason } from "./toasts";

export interface ToastProps extends ToastSpec {
  onHold: (reason: HoldReason) => void;
  onRelease: (reason: HoldReason) => void;
  onDone: () => void;
}

/** Confirms an action whose result is not on screen; announced politely (DESIGN §4.3). */
export function Toast(props: ToastProps) {
  return (
    <div
      class="bw-toast"
      data-severity={props.severity}
      role="status"
      onPointerEnter={() => props.onHold("pointer")}
      onPointerLeave={() => props.onRelease("pointer")}
      onFocusIn={() => props.onHold("focus")}
      onFocusOut={() => props.onRelease("focus")}
    >
      <span class="bw-toast-message"><Prose text={props.message} /></span>
      {props.action === undefined ? null : (
        <button
          type="button"
          class="bw-toast-action"
          onClick={() => {
            props.action?.onClick();
            props.onDone();
          }}
        >
          {props.action.label}
        </button>
      )}
    </div>
  );
}
