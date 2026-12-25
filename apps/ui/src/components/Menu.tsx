import { DropdownMenu } from "@kobalte/core/dropdown-menu";
import { Check, ChevronRight } from "lucide-solid";
import { Index, Show } from "solid-js";

import { closeUnderCover, useCover } from "./cover";
import { initialFocus } from "./menuFocus";
import { PluginText } from "./PluginText";
import "./menu.css";

export interface MenuAnchor {
  x: number;
  y: number;
  width: number;
  height: number;
  isKeyboard?: boolean;
}

export interface MenuItemSpec {
  id: string;
  label: string;
  items?: MenuItemSpec[];
  /** Set for an item that switches something on or off; read as a checkbox. */
  isChecked?: boolean;
  isDisabled?: boolean;
  hint?: string;
  /** Stays reachable by the keyboard; choosing it does nothing. `describedBy` names the line that says why. */
  isUnavailable?: boolean;
  describedBy?: string;
  isNote?: boolean;
  isFromPlugin?: boolean;
}

export interface MenuProps {
  label: string;
  /** `null` while closed. */
  anchor: MenuAnchor | null;
  groups: MenuItemSpec[][];
  onSelect: (id: string) => void;
  onClose: () => void;
}

export function Menu(props: MenuProps) {
  let opener: HTMLElement | null = null;
  let content: HTMLDivElement | undefined;
  // Focused once the menu's own list has taken focus.
  let wanted: string | undefined;
  const cover = useCover();
  closeUnderCover(
    () => props.anchor !== null,
    () => props.onClose(),
    () => opener,
  );
  return (
    <DropdownMenu open={props.anchor !== null && !cover.isOn()} onOpenChange={(isOpen) => !isOpen && props.onClose()} getAnchorRect={() => props.anchor ?? undefined} placement="bottom-start" gutter={0}>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          class="bw-menu"
          aria-label={props.label}
          ref={content}
          onOpenAutoFocus={(event) => {
            opener = document.activeElement as HTMLElement | null;
            wanted = initialFocus(props.anchor, props.groups);
            if (wanted !== undefined) {
              event.preventDefault();
            }
          }}
          onFocus={(event: FocusEvent) => {
            if (wanted !== undefined && event.target === content) {
              focusItem(content, wanted);
              wanted = undefined;
            }
          }}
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

function focusItem(content: HTMLElement | undefined, id: string): void {
  content?.querySelector<HTMLElement>(`[data-menu-item="${CSS.escape(id)}"]`)?.focus();
}

function MenuEntry(props: { item: MenuItemSpec; onSelect: (id: string) => void }) {
  return (
    <Show when={props.item.items} fallback={<Leaf item={props.item} onSelect={props.onSelect} />}>
      {(items) => (
        <DropdownMenu.Sub overlap gutter={4}>
          <DropdownMenu.SubTrigger class="bw-menu-item bw-menu-sub-trigger" data-menu-item={props.item.id} disabled={props.item.isDisabled}>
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
  if (props.item.isNote === true) {
    return (
      <p class="bw-menu-note" id={`bw-menu-${props.item.id}`}>
        {props.item.label}
      </p>
    );
  }
  if (props.item.isUnavailable === true) {
    return (
      <DropdownMenu.Item class="bw-menu-item" data-menu-item={props.item.id} aria-disabled="true" aria-describedby={props.item.describedBy} title={props.item.hint} closeOnSelect={false}>
        {props.item.label}
      </DropdownMenu.Item>
    );
  }
  return (
    <Show
      when={props.item.isChecked !== undefined}
      fallback={
        <DropdownMenu.Item class="bw-menu-item" data-menu-item={props.item.id} disabled={props.item.isDisabled} title={props.item.hint} onSelect={() => props.onSelect(props.item.id)}>
          {props.item.isFromPlugin === true ? <PluginText text={props.item.label} /> : props.item.label}
        </DropdownMenu.Item>
      }
    >
      <DropdownMenu.CheckboxItem class="bw-menu-item bw-menu-check" data-menu-item={props.item.id} checked={props.item.isChecked} disabled={props.item.isDisabled} onChange={() => props.onSelect(props.item.id)}>
        <DropdownMenu.ItemIndicator class="bw-menu-check-mark">
          <Check size={14} stroke-width={1.75} aria-hidden={true} />
        </DropdownMenu.ItemIndicator>
        {props.item.label}
      </DropdownMenu.CheckboxItem>
    </Show>
  );
}
