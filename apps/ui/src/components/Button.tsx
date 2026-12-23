import { Button as Primitive } from "@kobalte/core/button";
import type { JSX } from "solid-js";

export interface ButtonProps {
  variant?: "primary" | "secondary" | "destructive";
  onClick?: () => void;
  disabled?: boolean;
  /** The accessible name, when the visible text alone is ambiguous. */
  label?: string;
  /** The id of what explains the button, such as why it is disabled. */
  describedBy?: string | undefined;
  /** Its work is under way: it says so, keeps the focus, and takes no second press. */
  isBusy?: boolean;
  children: JSX.Element;
}

/** Buttons are verbs that say the outcome (DESIGN §2). */
export function Button(props: ButtonProps) {
  return (
    <Primitive class="bw-button" data-variant={props.variant ?? "secondary"} disabled={props.disabled} aria-label={props.label} aria-describedby={props.describedBy} aria-busy={props.isBusy} onClick={() => props.isBusy !== true && props.onClick?.()}>
      {props.children}
    </Primitive>
  );
}
