import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { createSidebarState, loadView } from "./state";
import { ALL, type View } from "./views";

function storage(initial: Record<string, string> = {}) {
  const items = new Map(Object.entries(initial));
  return { getItem: (key: string) => items.get(key) ?? null, setItem: (key: string, value: string) => void items.set(key, value) };
}

function queue(id: string) {
  return { id, name: id, isDefault: false, isPaused: false, maxActive: 1 };
}

const failed: View = { kind: "state", state: "failed" };

describe("selected view", () => {
  it("is All on the first launch", () => {
    expect(loadView(storage())).toEqual(ALL);
  });

  it("is the last view used on the next launch", () => {
    const kept = storage();
    createRoot((dispose) => {
      createSidebarState(kept).select(failed);
      dispose();
    });

    expect(createRoot(() => createSidebarState(kept).view())).toEqual(failed);
  });

  it("falls back to All when the stored text names no view", () => {
    expect(loadView(storage({ "sidebar-view": "state:bogus" }))).toEqual(ALL);
  });

  it("falls back to All once the stored queue is not among the queues", () => {
    createRoot((dispose) => {
      const state = createSidebarState(storage({ "sidebar-view": "queue:gone" }));
      expect(state.view()).toEqual({ kind: "queue", id: "gone" });

      state.setQueues([queue("q1")]);

      expect(state.view()).toEqual(ALL);
      dispose();
    });
  });

  it("keeps a stored queue view that still exists", () => {
    createRoot((dispose) => {
      const state = createSidebarState(storage({ "sidebar-view": "queue:q1" }));
      state.setQueues([queue("q1")]);

      expect(state.view()).toEqual({ kind: "queue", id: "q1" });
      dispose();
    });
  });

  it("opens the view a key names, and ignores one that names none", () => {
    createRoot((dispose) => {
      const state = createSidebarState(storage());

      state.selectKey("state:failed");
      expect(state.view()).toEqual(failed);

      state.selectKey("state:bogus");
      expect(state.view()).toEqual(failed);
      dispose();
    });
  });
});
