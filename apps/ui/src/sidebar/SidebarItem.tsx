import { List, ListOrdered } from "lucide-solid";
import { type JSX, Show } from "solid-js";

import { StateIcon } from "../jobs/icons";
import { type View, viewKey } from "./views";

const countFormat = new Intl.NumberFormat();

function ViewIcon(props: { view: View }): JSX.Element {
  switch (props.view.kind) {
    case "all":
      return <List size={16} stroke-width={1.75} aria-hidden={true} />;
    case "state":
      return <StateIcon state={props.view.state} />;
    case "queue":
      return <ListOrdered size={16} stroke-width={1.75} aria-hidden={true} />;
  }
}

export interface SidebarItemProps {
  view: View;
  label: string;
  /** Absent until the jobs have loaded. */
  count: number | undefined;
  isSelected: boolean;
  /** The one item Tab reaches; arrows move within. */
  isTabStop: boolean;
  onSelect: (view: View) => void;
}

export function SidebarItem(props: SidebarItemProps) {
  return (
    <li>
      <button
        type="button"
        class="sidebar-item"
        data-view-key={viewKey(props.view)}
        aria-current={props.isSelected ? "page" : undefined}
        tabIndex={props.isTabStop ? 0 : -1}
        onClick={() => props.onSelect(props.view)}
      >
        <ViewIcon view={props.view} />
        <span class="sidebar-label">{props.label}</span>
        <Show when={props.count !== undefined}>
          <span class="sidebar-count numeric">{countFormat.format(props.count ?? 0)}</span>
        </Show>
      </button>
    </li>
  );
}
