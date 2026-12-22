import { AppWindow, Archive, Disc3, File as FileIcon, FileText, Film, Folder, Image as ImageIcon, List, ListOrdered, Music } from "lucide-solid";
import { type Component, type JSX, Show } from "solid-js";

import { StateIcon } from "../jobs/icons";
import { type View, viewKey } from "./views";

const countFormat = new Intl.NumberFormat();

/** One icon for each built-in category; the person's own share a folder. */
const CATEGORY_ICONS: Readonly<Record<string, Component<{ size: number; "stroke-width": number; "aria-hidden": boolean }>>> = {
  documents: FileText,
  archives: Archive,
  audio: Music,
  video: Film,
  images: ImageIcon,
  programs: AppWindow,
  disk_images: Disc3,
  other: FileIcon,
};

function ViewIcon(props: { view: View }): JSX.Element {
  switch (props.view.kind) {
    case "all":
      return <List size={16} stroke-width={1.75} aria-hidden={true} />;
    case "state":
      return <StateIcon state={props.view.state} />;
    case "queue":
      return <ListOrdered size={16} stroke-width={1.75} aria-hidden={true} />;
    case "category": {
      const Icon = CATEGORY_ICONS[props.view.id] ?? Folder;
      return <Icon size={16} stroke-width={1.75} aria-hidden={true} />;
    }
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
  /** For a queue that can be moved and has a menu. */
  queue?: QueueItemHandlers;
}

export interface QueueItemHandlers {
  id: string;
  isMovable: boolean;
  isDragged: boolean;
  /** Where a drag would drop, drawn as a line. */
  dropEdge: "before" | "after" | undefined;
  /** The click that ends a drag opens nothing. */
  isClickIgnored: () => boolean;
  onPointerDown: (event: PointerEvent) => void;
  onContextMenu: (event: MouseEvent) => void;
  onKey: (event: KeyboardEvent) => void;
}

export function SidebarItem(props: SidebarItemProps) {
  return (
    <li data-drop={props.queue?.dropEdge}>
      <button
        type="button"
        class="sidebar-item"
        data-view-key={viewKey(props.view)}
        data-queue-id={props.queue?.id}
        data-dragged={props.queue?.isDragged === true ? "" : undefined}
        aria-current={props.isSelected ? "page" : undefined}
        aria-keyshortcuts={props.queue?.isMovable === true ? "Alt+ArrowUp Alt+ArrowDown" : undefined}
        tabIndex={props.isTabStop ? 0 : -1}
        onClick={() => props.queue?.isClickIgnored() !== true && props.onSelect(props.view)}
        onKeyDown={(event) => props.queue?.onKey(event)}
        onPointerDown={(event) => props.queue?.onPointerDown(event)}
        onContextMenu={(event) => props.queue?.onContextMenu(event)}
      >
        <ViewIcon view={props.view} />
        <span class="sidebar-label" title={props.label}>{props.label}</span>
        <Show when={props.count !== undefined}>
          <span class="sidebar-count numeric">{countFormat.format(props.count ?? 0)}</span>
        </Show>
      </button>
    </li>
  );
}
