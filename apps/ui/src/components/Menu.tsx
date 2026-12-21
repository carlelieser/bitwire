import { DropdownMenu } from "@kobalte/core/dropdown-menu";
import { For } from "solid-js";

import "./menu.css";

/** Where the menu opens: a point (a right-click) or a control's box. */
export interface MenuAnchor {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface MenuItemSpec {
  id: string;
  label: string;
}

export interface MenuProps {
  /** The menu's accessible name. */
  label: string;
  /** `null` while closed. */
  anchor: MenuAnchor | null;
  /** Items in groups, a rule between groups. */
  groups: MenuItemSpec[][];
  onSelect: (id: string) => void;
  onClose: () => void;
}

/** A menu of actions that opens where it is asked to, such as at a right-click. Focus returns to what had it. */
export function Menu(props: MenuProps) {
  let opener: HTMLElement | null = null;
  return (
    <DropdownMenu open={props.anchor !== null} onOpenChange={(isOpen) => !isOpen && props.onClose()} getAnchorRect={() => props.anchor ?? undefined} placement="bottom-start" gutter={0}>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          class="bw-menu"
          aria-label={props.label}
          onOpenAutoFocus={() => (opener = document.activeElement as HTMLElement | null)}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            opener?.focus();
          }}
        >
          <For each={props.groups}>
            {(group, index) => (
              <>
                {index() > 0 && <DropdownMenu.Separator class="bw-menu-separator" />}
                <DropdownMenu.Group>
                  <For each={group}>
                    {(item) => (
                      <DropdownMenu.Item class="bw-menu-item" onSelect={() => props.onSelect(item.id)}>
                        {item.label}
                      </DropdownMenu.Item>
                    )}
                  </For>
                </DropdownMenu.Group>
              </>
            )}
          </For>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu>
  );
}
