import { Button as Primitive } from "@kobalte/core/button";
import type { JSX } from "solid-js";

export interface ButtonProps {
  variant?: "primary" | "secondary" | "destructive";
  onClick?: () => void;
  disabled?: boolean;
  /** The accessible name, when the visible text alone is ambiguous. */
  label?: string;
  children: JSX.Element;
}

/** Buttons are verbs that say the outcome (DESIGN §2). */
export function Button(props: ButtonProps) {
  return (
    <Primitive class="bw-button" data-variant={props.variant ?? "secondary"} disabled={props.disabled} aria-label={props.label} onClick={() => props.onClick?.()}>
      {props.children}
    </Primitive>
  );
}
