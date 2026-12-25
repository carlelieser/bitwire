import { Button as Primitive } from "@kobalte/core/button";
import type { JSX } from "solid-js";

export interface ButtonProps {
  variant?: "primary" | "secondary" | "destructive";
  onClick?: (event: MouseEvent) => void;
  hasMenu?: boolean;
  disabled?: boolean;
  /** For when the visible text alone is ambiguous. */
  label?: string;
  describedBy?: string | undefined;
  /** Keeps the focus and takes no second press. */
  isBusy?: boolean;
  hint?: string;
  children: JSX.Element;
}

export function Button(props: ButtonProps) {
  return (
    <Primitive class="bw-button" data-variant={props.variant ?? "secondary"} disabled={props.disabled} aria-label={props.label} aria-describedby={props.describedBy} aria-busy={props.isBusy} aria-haspopup={props.hasMenu === true ? "menu" : undefined} title={props.hint} onClick={(event: MouseEvent) => props.isBusy !== true && props.onClick?.(event)}>
      {props.children}
    </Primitive>
  );
}
