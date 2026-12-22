// The pane's width and last tab, kept across jobs and launches.

import { createSignal } from "solid-js";

const TABS = ["overview", "connections", "integrity", "log", "request"] as const;

export type Tab = (typeof TABS)[number];

export const MIN_WIDTH = 300;
export const MAX_WIDTH = 560;
export const DEFAULT_WIDTH = 360;

const WIDTH_KEY = "detail-pane-width";
const TAB_KEY = "detail-pane-tab";

/** Within the limits, and the default when nothing usable was stored. */
export function paneWidth(wanted: number): number {
  return Number.isFinite(wanted) && wanted > 0 ? Math.round(Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, wanted))) : DEFAULT_WIDTH;
}

export function createLayout(storage: Pick<Storage, "getItem" | "setItem">) {
  const [width, setWidth] = createSignal(paneWidth(Number(storage.getItem(WIDTH_KEY))));
  const [tab, setTab] = createSignal<Tab>(TABS.find((known) => known === storage.getItem(TAB_KEY)) ?? "overview");
  return {
    width,
    tab,
    resize: (wanted: number) => {
      setWidth(paneWidth(wanted));
      storage.setItem(WIDTH_KEY, String(width()));
    },
    show: (next: Tab) => {
      setTab(next);
      storage.setItem(TAB_KEY, next);
    },
  };
}

export type Layout = ReturnType<typeof createLayout>;
