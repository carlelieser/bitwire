// The shell learns which view the window shows, so the tray counts failures
// as seen only while the Failed view is open (FEATURES §5 "Tray and menu bar").

import { type Accessor, createEffect, createMemo, on } from "solid-js";

import { type View, viewKey } from "./views";

/** Calls `tell` with the view's stored key now and whenever another view is chosen. */
export function reportShownView(view: Accessor<View>, tell: (key: string) => void): void {
  const key = createMemo(() => viewKey(view()));
  createEffect(on(key, tell));
}
