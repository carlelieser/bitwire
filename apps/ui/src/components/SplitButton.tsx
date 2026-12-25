import { DropdownMenu } from "@kobalte/core/dropdown-menu";
import { ChevronDown } from "lucide-solid";
import { createSignal, For } from "solid-js";

import { closeUnderCover, useCover } from "./cover";

export interface SplitButtonProps {
  label: string;
  onClick: () => void;
  /** Unavailable: announced so, still focusable, and doing nothing when pressed, so its `describedBy` text can be heard. The menu's toggle is disabled outright, since nothing in it is to be reached. */
  disabled?: boolean;
  /** The id of the text that says why the button is disabled. */
  describedBy?: string | undefined;
  /** Other ways to do the same thing, in the menu beside the button. */
  alternatives: { label: string; onSelect: () => void }[];
}

/** A primary action with its alternatives a click away (FEATURES §5 "Add dialog"). */
export function SplitButton(props: SplitButtonProps) {
  const cover = useCover();
  const [isOpen, setOpen] = createSignal(false);
  let toggle: HTMLButtonElement | undefined;
  closeUnderCover(isOpen, () => setOpen(false), () => toggle);
  return (
    <div class="bw-split-button">
      <button type="button" class="bw-button" data-variant="primary" aria-disabled={props.disabled === true ? true : undefined} aria-describedby={props.describedBy} onClick={() => !props.disabled && props.onClick()}>
        {props.label}
      </button>
      <DropdownMenu open={isOpen() && !cover.isOn()} onOpenChange={setOpen}>
        <DropdownMenu.Trigger ref={toggle} class="bw-button bw-split-toggle" data-variant="primary" disabled={props.disabled} aria-label={`More ways to ${props.label.toLowerCase()}`}>
          <ChevronDown size={16} stroke-width={1.75} aria-hidden={true} />
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content class="bw-menu">
            <For each={props.alternatives}>
              {(alternative) => (
                <DropdownMenu.Item class="bw-menu-item" onSelect={() => alternative.onSelect()}>
                  {alternative.label}
                </DropdownMenu.Item>
              )}
            </For>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu>
    </div>
  );
}
