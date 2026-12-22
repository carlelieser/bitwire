import { describe, expect, it } from "vitest";

import { createLayout } from "./layout";

function storage(stored: Record<string, string> = {}) {
  const values = new Map(Object.entries(stored));
  return { getItem: (key: string) => values.get(key) ?? null, setItem: (key: string, value: string) => void values.set(key, value) };
}

describe("pane layout", () => {
  it("starts at the default width on Overview, even from damaged storage", () => {
    const layout = createLayout(storage({ "detail-pane-width": "wide", "detail-pane-tab": "gone" }));

    expect(layout.width()).toBe(360);
    expect(layout.tab()).toBe("overview");
  });

  it("keeps the width within limits and both choices across launches", () => {
    const kept = storage();
    const layout = createLayout(kept);
    layout.resize(9000);
    layout.show("connections");
    expect(createLayout(kept).tab()).toBe("connections");
    layout.show("integrity");
    expect(createLayout(kept).width()).toBe(560);
    expect(createLayout(kept).tab()).toBe("integrity");

    layout.resize(10);
    expect(createLayout(kept).width()).toBe(300);
  });

  it("keeps the Request tab across launches", () => {
    const kept = storage();
    createLayout(kept).show("request");

    expect(createLayout(kept).tab()).toBe("request");
  });
});
