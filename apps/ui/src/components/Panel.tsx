import { type JSX, onCleanup } from "solid-js";

import "./panel.css";

export interface PanelProps {
  title: string;
  onClose: () => void;
  children: JSX.Element;
  footer: JSX.Element;
}

/** A sheet's content filling a window of its own: Esc closes it (DESIGN §2). */
export function Panel(props: PanelProps) {
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Escape" && !event.defaultPrevented) {
      event.preventDefault();
      props.onClose();
    }
  };
  document.addEventListener("keydown", onKeyDown);
  onCleanup(() => document.removeEventListener("keydown", onKeyDown));
  return (
    <section class="bw-panel" aria-labelledby="bw-panel-title">
      <h1 id="bw-panel-title" class="bw-sheet-title">
        {props.title}
      </h1>
      <div class="bw-sheet-body">{props.children}</div>
      <div class="bw-sheet-footer">{props.footer}</div>
    </section>
  );
}
