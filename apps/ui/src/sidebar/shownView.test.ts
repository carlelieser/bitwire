import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { reportShownView } from "./shownView";
import type { View } from "./views";

describe("reportShownView", () => {
  it("tells the shell the shown view at once and on each change of view", () => {
    const told: string[] = [];
    const [view, setView] = createSignal<View>({ kind: "all" });
    createRoot(() => reportShownView(view, (key) => told.push(key)));

    setView({ kind: "state", state: "failed" });
    setView({ kind: "state", state: "failed" });
    setView({ kind: "queue", id: "q2" });

    expect(told).toEqual(["all", "state:failed", "queue:q2"]);
  });
});
