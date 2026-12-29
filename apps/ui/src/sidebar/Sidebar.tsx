import { createMemo, For, type JSX, Show } from "solid-js";

import type { Scheduler } from "../engine/scheduler";
import { viewLabel } from "../jobs/format";
import { message } from "../i18n";
import { countOf } from "./counts";
import { isNavKey, moveFocus } from "./navigation";
import type { QueueControls } from "./queueControls";
import { QueueDialogs } from "./QueueDialogs";
import { QueueGroup } from "./QueueGroup";
import { type QueueItemHandlers, SidebarItem } from "./SidebarItem";
import type { SidebarState } from "./state";
import type { FolderPicker } from "../shell";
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

function navigate(keys: () => readonly string[]) {
  return (event: KeyboardEvent) => {
    const item = (event.target as HTMLElement).closest<HTMLElement>("[data-view-key]");
    if (item === null || event.altKey || !isNavKey(event.key)) {
      return;
    }
    event.preventDefault();
    const next = moveFocus(keys(), item.dataset["viewKey"] ?? "", event.key);
    item.closest("nav")?.querySelector<HTMLElement>(`[data-view-key="${CSS.escape(next ?? "")}"]`)?.focus();
  };
}

export interface SidebarProps {
  state: SidebarState;
  controls: QueueControls;
  /** The engine is away: queues can't be changed. */
  isDimmed: () => boolean;
  isMac: boolean;
  chooseFolder: FolderPicker;
  scheduler?: Scheduler;
}

export function Sidebar(props: SidebarProps) {
  const { state } = props;
  const queues = () => state.queues() ?? [];
  const categoryIds = createMemo(() => state.categories().map((category) => category.id));
  const categoryName = (id: string) => state.categories().find((category) => category.id === id)?.name ?? "";
  const keys = createMemo(() => [ALL, ...STATE_VIEWS, ...queues().map((queue): View => ({ kind: "queue", id: queue.id })), ...categoryIds().map((id): View => ({ kind: "category", id }))].map(viewKey));
  const tabStop = createMemo(() => (keys().includes(viewKey(state.view())) ? viewKey(state.view()) : viewKey(ALL)));
  const item = (view: View, label: () => string, queue?: QueueItemHandlers) => (
    <SidebarItem
      view={view}
      label={label()}
      count={shownCount(state, view)}
      isSelected={viewKey(state.view()) === viewKey(view)}
      isTabStop={tabStop() === viewKey(view)}
      onSelect={state.select}
      queue={queue}
    />
  );
  return (
    <nav class="sidebar" aria-label={message("sidebar-views-label")} onKeyDown={navigate(keys)}>
      <span class="wordmark">{message("sidebar-wordmark")}</span>
      <ul>{item(ALL, () => message("sidebar-all"))}</ul>
      <Group title={message("sidebar-states-heading")}>
        <For each={STATE_VIEWS}>{(view) => item(view, () => (view.kind === "state" ? viewLabel(view.state) : ""))}</For>
      </Group>
      <Show when={state.queues() !== null}>
        <QueueGroup queues={queues()} controls={props.controls} isDimmed={props.isDimmed()} isMac={props.isMac} item={item} />
        <QueueDialogs state={state} controls={props.controls} chooseFolder={props.chooseFolder} scheduler={props.scheduler} />
      </Show>
      <Group title={message("sidebar-categories-heading")}>
        <For each={categoryIds()}>{(id) => item({ kind: "category", id }, () => categoryName(id))}</For>
      </Group>
    </nav>
  );
}

function shownCount(state: SidebarState, view: View): number | undefined {
  const counts = state.counts();
  return counts === null ? undefined : countOf(counts, view);
}
