import { describe, expect, it } from "vitest";

import { isNavKey, moveFocus, queueKey } from "./navigation";

const keys = ["all", "state:downloading", "state:queued", "queue:q1"];

describe("sidebar keyboard movement", () => {
  it("steps down and up", () => {
    expect(moveFocus(keys, "all", "ArrowDown")).toBe("state:downloading");
    expect(moveFocus(keys, "queue:q1", "ArrowUp")).toBe("state:queued");
  });

  it("stops at the ends instead of wrapping", () => {
    expect(moveFocus(keys, "all", "ArrowUp")).toBe("all");
    expect(moveFocus(keys, "queue:q1", "ArrowDown")).toBe("queue:q1");
  });

  it("jumps to the first and last", () => {
    expect(moveFocus(keys, "state:queued", "Home")).toBe("all");
    expect(moveFocus(keys, "state:queued", "End")).toBe("queue:q1");
  });

  it("starts at the first when focus is on none of them", () => {
    expect(moveFocus(keys, "queue:gone", "ArrowDown")).toBe("all");
  });

  it("answers nothing when there are no items, and knows its keys", () => {
    expect(moveFocus([], "all", "End")).toBeUndefined();
    expect(["ArrowDown", "Home", "a"].map(isNavKey)).toEqual([true, true, false]);
  });
});

describe("queue item keys", () => {
  const press = (key: string, modifiers: { altKey?: boolean; shiftKey?: boolean } = {}) => queueKey({ key, altKey: false, shiftKey: false, ...modifiers });

  it("moves the queue with Alt+↑ and Alt+↓", () => {
    expect(press("ArrowUp", { altKey: true })).toEqual({ type: "move", step: -1 });
    expect(press("ArrowDown", { altKey: true })).toEqual({ type: "move", step: 1 });
  });

  it("opens the menu with Shift+F10 or the Menu key", () => {
    expect(press("F10", { shiftKey: true })).toEqual({ type: "menu" });
    expect(press("ContextMenu")).toEqual({ type: "menu" });
  });

  it("leaves plain arrows, F10, and other Alt keys to focus movement", () => {
    expect(press("ArrowUp")).toBeUndefined();
    expect(press("F10")).toBeUndefined();
    expect(press("Home", { altKey: true })).toBeUndefined();
  });
});
