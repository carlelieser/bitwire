import { DropdownMenu } from "@kobalte/core/dropdown-menu";
import { ChevronDown } from "lucide-solid";
import { createSignal, For } from "solid-js";

import { closeUnderCover, useCover } from "./cover";
import { message } from "../i18n";

export interface SplitButtonProps {
  label: string;
  onClick: () => void;
  /** Stays focusable and does nothing when pressed, so its `describedBy` text can be heard; the menu's toggle is disabled outright. */
  disabled?: boolean;
  describedBy?: string | undefined;
  alternatives: { label: string; onSelect: () => void }[];
}

/** FEATURES §5 "Add dialog". */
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
        <DropdownMenu.Trigger ref={toggle} class="bw-button bw-split-toggle" data-variant="primary" disabled={props.disabled} aria-label={message("components-more-ways", { label: props.label.toLowerCase() })}>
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
