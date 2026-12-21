import { DropdownMenu } from "@kobalte/core/dropdown-menu";
import { Check, ChevronRight } from "lucide-solid";
import { Index, Show } from "solid-js";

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
  /** Opens a submenu of these instead of choosing the item. */
  items?: MenuItemSpec[];
  /** Set for an item that switches something on or off; the menu reads it as a checkbox. */
  isChecked?: boolean;
  isDisabled?: boolean;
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
          <Index each={props.groups}>
            {(group, index) => (
              <>
                {index > 0 && <DropdownMenu.Separator class="bw-menu-separator" />}
                <DropdownMenu.Group>
                  <Index each={group()}>{(item) => <MenuEntry item={item()} onSelect={props.onSelect} />}</Index>
                </DropdownMenu.Group>
              </>
            )}
          </Index>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu>
  );
}

function MenuEntry(props: { item: MenuItemSpec; onSelect: (id: string) => void }) {
  return (
    <Show when={props.item.items} fallback={<Leaf item={props.item} onSelect={props.onSelect} />}>
      {(items) => (
        <DropdownMenu.Sub overlap gutter={4}>
          <DropdownMenu.SubTrigger class="bw-menu-item bw-menu-sub-trigger" disabled={props.item.isDisabled}>
            {props.item.label}
            <ChevronRight size={14} stroke-width={1.75} aria-hidden={true} />
          </DropdownMenu.SubTrigger>
          <DropdownMenu.Portal>
            <DropdownMenu.SubContent class="bw-menu" aria-label={props.item.label}>
              <Index each={items()}>{(item) => <MenuEntry item={item()} onSelect={props.onSelect} />}</Index>
            </DropdownMenu.SubContent>
          </DropdownMenu.Portal>
        </DropdownMenu.Sub>
      )}
    </Show>
  );
}

function Leaf(props: { item: MenuItemSpec; onSelect: (id: string) => void }) {
  return (
    <Show
      when={props.item.isChecked !== undefined}
      fallback={
        <DropdownMenu.Item class="bw-menu-item" disabled={props.item.isDisabled} onSelect={() => props.onSelect(props.item.id)}>
          {props.item.label}
        </DropdownMenu.Item>
      }
    >
      <DropdownMenu.CheckboxItem class="bw-menu-item bw-menu-check" checked={props.item.isChecked} disabled={props.item.isDisabled} onChange={() => props.onSelect(props.item.id)}>
        <DropdownMenu.ItemIndicator class="bw-menu-check-mark">
          <Check size={14} stroke-width={1.75} aria-hidden={true} />
        </DropdownMenu.ItemIndicator>
        {props.item.label}
      </DropdownMenu.CheckboxItem>
    </Show>
  );
}
