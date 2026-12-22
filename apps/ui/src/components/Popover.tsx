import { Popover as Primitive } from "@kobalte/core/popover";
import type { JSX } from "solid-js";

import "./popover.css";

export interface PopoverProps {
  /** The popover's accessible name. */
  label: string;
  /** What the control that opens it shows. */
  trigger: JSX.Element;
  isOpen: boolean;
  isDisabled?: boolean;
  onOpenChange: (isOpen: boolean) => void;
  children: JSX.Element;
}

/** Controls that open above the control that asked for them, such as the status bar's (DESIGN §4.3). */
export function Popover(props: PopoverProps) {
  return (
    <Primitive open={props.isOpen} onOpenChange={props.onOpenChange} placement="top-start" gutter={4}>
      <Primitive.Trigger class="bw-popover-trigger" disabled={props.isDisabled}>
        {props.trigger}
      </Primitive.Trigger>
      <Primitive.Portal>
        <Primitive.Content class="bw-menu bw-popover" aria-label={props.label}>
          {props.children}
        </Primitive.Content>
      </Primitive.Portal>
    </Primitive>
  );
}
