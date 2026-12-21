// Where a job's context menu opens.

import type { MenuAnchor } from "../components";

/** At the pointer. */
export function pointAnchor(event: MouseEvent): MenuAnchor {
  return { x: event.clientX, y: event.clientY, width: 0, height: 0 };
}

/** At a control's box, such as the detail pane's ⋯ button; `isKeyboard` when a key or an Enter press opened it. */
export function boxAnchor(element: Element, isKeyboard = false): MenuAnchor {
  const { left, top, width, height } = element.getBoundingClientRect();
  return { x: left, y: top, width, height, isKeyboard };
}

/** Under the row's name, for the keyboard; `null` when the row is not drawn. */
export function rowAnchor(id: string): MenuAnchor | null {
  const row = document.getElementById(`job-${id}`);
  if (row === null) {
    return null;
  }
  const { left, top, height } = row.getBoundingClientRect();
  return { x: left, y: top, width: 0, height, isKeyboard: true };
}
