// Where a job's context menu opens.

import type { MenuAnchor } from "../components";

/** At the pointer. */
export function pointAnchor(event: MouseEvent): MenuAnchor {
  return { x: event.clientX, y: event.clientY, width: 0, height: 0 };
}

/** At a control's box, such as the detail pane's ⋯ button. */
export function boxAnchor(element: Element): MenuAnchor {
  const { left, top, width, height } = element.getBoundingClientRect();
  return { x: left, y: top, width, height };
}

/** Under the row's name, for the keyboard; `null` when the row is not drawn. */
export function rowAnchor(id: string): MenuAnchor | null {
  const row = document.getElementById(`job-${id}`);
  if (row === null) {
    return null;
  }
  const { left, top, height } = row.getBoundingClientRect();
  return { x: left, y: top, width: 0, height };
}
