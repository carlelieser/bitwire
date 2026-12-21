// The sidebar (FEATURES §5 "Sidebar"): All, the states, then the queues,
// each with a live count. Categories and tags are not built yet.

import { createMemo, For, type JSX, Show } from "solid-js";

import { VIEW_LABELS } from "../jobs/format";
import { countOf } from "./counts";
import { isNavKey, moveFocus } from "./navigation";
import { SidebarItem } from "./SidebarItem";
import type { SidebarState } from "./state";
import { ALL, STATE_ORDER, type View, viewKey } from "./views";
import "./sidebar.css";

const STATE_VIEWS: readonly View[] = STATE_ORDER.map((state) => ({ kind: "state", state }));

function Group(props: { title: string; children: JSX.Element }) {
  const heading = `sidebar-${props.title.toLowerCase()}`;
  return (
    <div role="group" aria-labelledby={heading}>
      <h2 id={heading} class="sidebar-heading">
        {props.title}
      </h2>
      <ul>{props.children}</ul>
    </div>
  );
}

/** ↑/↓, Home and End move focus between items. */
function navigate(keys: () => readonly string[]) {
  return (event: KeyboardEvent) => {
    const item = (event.target as HTMLElement).closest<HTMLElement>("[data-view-key]");
    if (item === null || !isNavKey(event.key)) {
      return;
    }
    event.preventDefault();
    const next = moveFocus(keys(), item.dataset["viewKey"] ?? "", event.key);
    item.closest("nav")?.querySelector<HTMLElement>(`[data-view-key="${CSS.escape(next ?? "")}"]`)?.focus();
  };
}

export function Sidebar(props: { state: SidebarState }) {
  const { state } = props;
  const queues = () => state.queues() ?? [];
  const queueIds = createMemo(() => queues().map((queue) => queue.id));
  const queueName = (id: string) => queues().find((queue) => queue.id === id)?.name ?? "";
  const keys = createMemo(() => [ALL, ...STATE_VIEWS, ...queueIds().map((id): View => ({ kind: "queue", id }))].map(viewKey));
  const tabStop = createMemo(() => (keys().includes(viewKey(state.view())) ? viewKey(state.view()) : viewKey(ALL)));
  const item = (view: View, label: string) => (
    <SidebarItem
      view={view}
      label={label}
      count={shownCount(state, view)}
      isSelected={viewKey(state.view()) === viewKey(view)}
      isTabStop={tabStop() === viewKey(view)}
      onSelect={state.select}
    />
  );
  return (
    <nav class="sidebar" aria-label="Views" onKeyDown={navigate(keys)}>
      <span class="wordmark">Bitwire</span>
      <ul>{item(ALL, "All")}</ul>
      <Group title="States">
        <For each={STATE_VIEWS}>{(view) => item(view, view.kind === "state" ? VIEW_LABELS[view.state] : "")}</For>
      </Group>
      <Show when={state.queues() !== null}>
        <Group title="Queues">
          <For each={queueIds()}>{(id) => item({ kind: "queue", id }, queueName(id))}</For>
        </Group>
      </Show>
    </nav>
  );
}

function shownCount(state: SidebarState, view: View): number | undefined {
  const counts = state.counts();
  return counts === null ? undefined : countOf(counts, view);
}
