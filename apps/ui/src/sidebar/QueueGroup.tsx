// The Queues group (FEATURES §5 "Sidebar"): the default queue, then the
// user queues in their order. **+** creates a queue, each queue has a
// menu, and user queues move by drag or Alt+↑/↓.

import { Plus } from "lucide-solid";
import { createMemo, For, type JSX } from "solid-js";

import type { MenuAnchor } from "../components";
import type { QueueMoveParams, QueueView } from "../engine/rpc.gen";
import { boxAnchor, pointAnchor } from "../jobs/anchors";
import { queueKey } from "./navigation";
import type { QueueControls } from "./queueControls";
import { createQueueDrag, type QueueDrag } from "./queueDrag";
import { queueActions } from "./queueMenu";
import { stepMove } from "./queueOrder";
import type { QueueItemHandlers } from "./SidebarItem";
import type { View } from "./views";

export interface QueueGroupProps {
  queues: readonly QueueView[];
  controls: QueueControls;
  isDimmed: boolean;
  isMac: boolean;
  item: (view: View, label: () => string, queue: QueueItemHandlers) => JSX.Element;
}

function focusQueue(id: string) {
  document.querySelector<HTMLElement>(`.sidebar [data-queue-id="${CSS.escape(id)}"]`)?.focus();
}

/** Alt+↑/↓: one place up or down, keeping focus on the queue. */
function moveBy(props: QueueGroupProps, queue: QueueView, step: -1 | 1) {
  const params = props.isDimmed ? undefined : stepMove(movableIds(props.queues), queue.id, step);
  if (params !== undefined) {
    void props.controls.move(params, queue.name).then(() => focusQueue(params.id));
  }
}

/** The queue's item handlers; getters, so the drag state and the queue stay current. */
function handlers(props: QueueGroupProps, drag: QueueDrag, queue: () => QueueView): QueueItemHandlers {
  const openMenu = (anchor: MenuAnchor) => queueActions(queue(), props.isDimmed).length > 0 && props.controls.setMenu({ queue: queue(), anchor });
  return {
    get id() {
      return queue().id;
    },
    get isMovable() {
      return !queue().isDefault;
    },
    get isDragged() {
      return drag.dragging() === queue().id;
    },
    get dropEdge() {
      return drag.dropEdge(queue().id);
    },
    isClickIgnored: drag.wasDragged,
    onPointerDown: (event) => !props.isDimmed && !(props.isMac && event.ctrlKey) && drag.begin(event, queue().id),
    onContextMenu: (event) => {
      event.preventDefault();
      openMenu(pointAnchor(event));
    },
    onKey: (event) => {
      const intent = queueKey(event);
      if (intent !== undefined) {
        event.preventDefault();
        event.stopPropagation();
        if (intent.type === "menu") {
          openMenu(boxAnchor(event.currentTarget as Element, true));
        } else {
          moveBy(props, queue(), intent.step);
        }
      }
    },
  };
}

function movableIds(queues: readonly QueueView[]): string[] {
  return queues.filter((queue) => !queue.isDefault).map((queue) => queue.id);
}

export function QueueGroup(props: QueueGroupProps) {
  const ids = createMemo(() => props.queues.map((queue) => queue.id));
  const byId = (id: string) => props.queues.find((queue) => queue.id === id);
  const onMove = (params: QueueMoveParams) => void props.controls.move(params, byId(params.id)?.name ?? "").then(() => focusQueue(params.id));
  const drag = createQueueDrag(() => movableIds(props.queues), onMove);
  return (
    <div role="group" aria-labelledby="sidebar-queues">
      <div class="sidebar-heading-row">
        <h2 id="sidebar-queues" class="sidebar-heading">
          Queues
        </h2>
        <button type="button" class="sidebar-add" aria-label="New queue" title="New queue" disabled={props.isDimmed} onClick={() => props.controls.setEditing({})}>
          <Plus size={14} stroke-width={1.75} aria-hidden={true} />
        </button>
      </div>
      <ul>
        <For each={ids()}>
          {(id) => {
            const queue = () => byId(id) as QueueView;
            return props.item({ kind: "queue", id }, () => queue().name, handlers(props, drag, queue));
          }}
        </For>
      </ul>
    </div>
  );
}
