import { Button as Primitive } from "@kobalte/core/button";
import type { JSX } from "solid-js";

export interface ButtonProps {
  variant?: "primary" | "secondary" | "destructive";
  onClick?: () => void;
  disabled?: boolean;
  children: JSX.Element;
}

/** Buttons are verbs that say the outcome (DESIGN §2). */
export function Button(props: ButtonProps) {
  return (
    <Primitive class="bw-button" data-variant={props.variant ?? "secondary"} disabled={props.disabled} onClick={() => props.onClick?.()}>
      {props.children}
    </Primitive>
  );
}
