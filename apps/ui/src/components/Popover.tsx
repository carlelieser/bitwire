import { Popover as Primitive } from "@kobalte/core/popover";
import type { JSX } from "solid-js";

import { closeUnderCover, useCover } from "./cover";

import "./popover.css";

export interface PopoverProps {
  /** The popover's accessible name. */
  label: string;
  /** What the control that opens it shows. */
  trigger: JSX.Element;
  isOpen: boolean;
  isDisabled?: boolean;
  /** Where it opens from the control; above and from its start by default. */
  placement?: "top-start" | "bottom-end";
  /** The trigger's class, for a control that looks like a button; the plain status-bar look by default. */
  triggerClass?: string;
  /** The trigger's name and tooltip, for a trigger whose text can be hidden. */
  triggerName?: string;
  onOpenChange: (isOpen: boolean) => void;
  children: JSX.Element;
}

/** Controls that open above the control that asked for them, such as the status bar's (DESIGN §4.3). */
export function Popover(props: PopoverProps) {
  const cover = useCover();
  let trigger: HTMLButtonElement | undefined;
  closeUnderCover(
    () => props.isOpen,
    () => props.onOpenChange(false),
    () => trigger,
  );
  return (
    <Primitive open={props.isOpen && !cover.isOn()} onOpenChange={props.onOpenChange} placement={props.placement ?? "top-start"} gutter={4}>
      <Primitive.Trigger ref={trigger} class={props.triggerClass ?? "bw-popover-trigger"} aria-label={props.triggerName} title={props.triggerName} disabled={props.isDisabled}>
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
