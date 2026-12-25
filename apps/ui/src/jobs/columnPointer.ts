import type { ColumnKey } from "./columns";

/** Pixels the pointer must travel before a press on a title becomes a drag. */
export const DRAG_THRESHOLD = 4;

interface Drag {
  onMove: (event: PointerEvent) => void;
  onEnd: (event: PointerEvent) => void;
  onCancel: () => void;
}

export function trackPointer(start: PointerEvent, drag: Drag): void {
  const element = start.currentTarget as HTMLElement;
  element.setPointerCapture(start.pointerId);
  const finish = (action: () => void) => {
    element.removeEventListener("pointermove", drag.onMove);
    element.removeEventListener("pointerup", up);
    element.removeEventListener("pointercancel", cancel);
    document.removeEventListener("keydown", escape, true);
    action();
  };
  const up = (event: PointerEvent) => finish(() => drag.onEnd(event));
  const cancel = () => finish(drag.onCancel);
  const escape = (event: KeyboardEvent) => event.key === "Escape" && cancel();
  element.addEventListener("pointermove", drag.onMove);
  element.addEventListener("pointerup", up);
  element.addEventListener("pointercancel", cancel);
  document.addEventListener("keydown", escape, true);
}

export function columnAt(header: HTMLElement, clientX: number): ColumnKey | undefined {
  const cells = header.querySelectorAll<HTMLElement>("[data-column]");
  const hit = [...cells].find((cell) => {
    const box = cell.getBoundingClientRect();
    return clientX >= box.left && clientX < box.right;
  });
  return hit?.dataset["column"] as ColumnKey | undefined;
}
