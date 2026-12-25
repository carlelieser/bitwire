import { createEffect, createMemo, createSignal, For, onCleanup, onMount, Show } from "solid-js";

import { Button, Menu, type MenuAnchor, type MenuItemSpec } from "../components";
import { message } from "../i18n";
import { boxAnchor } from "../jobs/anchors";
import { fitCount, overflowGroups, paneParts } from "./paneActions";

const NOTE_ID = "detail-many-note";

interface Popup {
  anchor: MenuAnchor;
  groups: MenuItemSpec[][];
  label: string;
}

export interface ActionBarProps {
  /** The context menu's groups. */
  groups: readonly (readonly MenuItemSpec[])[];
  onSelect: (id: string) => void;
}

/** The menu's actions as buttons; those that don't fit the width go under More (FEATURES §5 "Detail pane"). */
export function ActionBar(props: ActionBarProps) {
  const parts = createMemo(() => paneParts(props.groups));
  const [shown, setShown] = createSignal(Number.MAX_SAFE_INTEGER);
  const [popup, setPopup] = createSignal<Popup | null>(null);
  let bar: HTMLDivElement | undefined;
  const measure = () => {
    if (bar === undefined) {
      return;
    }
    const widths = [...bar.querySelectorAll<HTMLElement>("[data-action]")].map((element) => element.offsetWidth);
    const more = bar.querySelector<HTMLElement>("[data-more]")?.offsetWidth ?? 0;
    setShown(fitCount(widths, bar.clientWidth, more, Number.parseFloat(getComputedStyle(bar).columnGap) || 0));
  };
  onMount(() => {
    const observer = new ResizeObserver(measure);
    if (bar !== undefined) {
      observer.observe(bar);
    }
    onCleanup(() => observer.disconnect());
  });
  createEffect(() => (parts(), measure()));
  const overflow = () => overflowGroups(parts().actions, shown(), parts().note);
  const open = (label: string, groups: MenuItemSpec[][]) => (event: MouseEvent) => setPopup({ anchor: boxAnchor(event.currentTarget as Element, event.detail === 0), groups, label });
  const press = (item: MenuItemSpec) => (item.items === undefined ? () => props.onSelect(item.id) : open(item.label, [item.items]));
  return (
    <>
      <div class="detail-actions" ref={bar} role="group" aria-label={message("detail-actions")}>
        <For each={parts().actions}>
          {(entry, index) => (
            <span class="detail-action" data-action data-group={entry.group} data-overflow={index() >= shown() ? "" : undefined} aria-hidden={index() >= shown() ? true : undefined}>
              <Button disabled={entry.item.isUnavailable === true} hint={entry.item.hint} describedBy={entry.item.isUnavailable === true ? NOTE_ID : undefined} hasMenu={entry.item.items !== undefined} onClick={press(entry.item)}>
                {entry.item.label}
              </Button>
            </span>
          )}
        </For>
        <span class="detail-action" data-more data-overflow={overflow().length === 0 ? "" : undefined} aria-hidden={overflow().length === 0 ? true : undefined}>
          <Button hasMenu onClick={open(message("detail-more-actions"), overflow())}>
            {message("detail-more")}
          </Button>
        </span>
      </div>
      <Show when={parts().note}>
        {(note) => (
          <p class="detail-note" id={NOTE_ID}>
            {note().label}
          </p>
        )}
      </Show>
      <Menu label={popup()?.label ?? ""} anchor={popup()?.anchor ?? null} groups={popup()?.groups ?? []} onSelect={props.onSelect} onClose={() => setPopup(null)} />
    </>
  );
}
