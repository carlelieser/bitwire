import { describe, expect, it } from "vitest";

import { type KeyInput, keyIntent } from "./keys";

const press = (key: string, more: Partial<KeyInput> = {}): KeyInput => ({ key, metaKey: false, ctrlKey: false, shiftKey: false, ...more });

describe("keyIntent", () => {
  it("moves with the arrows and extends with Shift", () => {
    expect(keyIntent(press("ArrowDown"), true)).toEqual({ type: "move", step: 1, extend: false });
    expect(keyIntent(press("ArrowUp", { shiftKey: true }), true)).toEqual({ type: "move", step: -1, extend: true });
  });

  it("selects all with ⌘ on macOS and Ctrl elsewhere, not the other way round", () => {
    expect(keyIntent(press("a", { metaKey: true }), true)).toEqual({ type: "select-all" });
    expect(keyIntent(press("a", { ctrlKey: true }), false)).toEqual({ type: "select-all" });
    expect(keyIntent(press("a", { ctrlKey: true }), true)).toBeUndefined();
    expect(keyIntent(press("a"), false)).toBeUndefined();
  });

  it("reveals with ⌘R on macOS and Ctrl+R elsewhere", () => {
    expect(keyIntent(press("r", { metaKey: true }), true)).toEqual({ type: "reveal" });
    expect(keyIntent(press("r", { ctrlKey: true }), false)).toEqual({ type: "reveal" });
    expect(keyIntent(press("r"), false)).toBeUndefined();
  });

  it("copies URLs with ⌘C on macOS and Ctrl+C elsewhere, and edits with ⌘E and Ctrl+E", () => {
    expect(keyIntent(press("c", { metaKey: true }), true)).toEqual({ type: "copy" });
    expect(keyIntent(press("c", { ctrlKey: true }), false)).toEqual({ type: "copy" });
    expect(keyIntent(press("c"), false)).toBeUndefined();
    expect(keyIntent(press("e", { metaKey: true }), true)).toEqual({ type: "edit" });
    expect(keyIntent(press("e", { ctrlKey: true }), false)).toEqual({ type: "edit" });
    expect(keyIntent(press("e", { ctrlKey: true }), true)).toBeUndefined();
  });

  it("removes with Delete, and with Backspace on macOS where that key is labelled delete", () => {
    expect(keyIntent(press("Delete"), false)).toEqual({ type: "remove" });
    expect(keyIntent(press("Backspace"), true)).toEqual({ type: "remove" });
    expect(keyIntent(press("Backspace"), false)).toBeUndefined();
  });

  it("opens the context menu with the Menu key or Shift+F10", () => {
    expect(keyIntent(press("ContextMenu"), false)).toEqual({ type: "menu" });
    expect(keyIntent(press("F10", { shiftKey: true }), true)).toEqual({ type: "menu" });
    expect(keyIntent(press("F10"), false)).toBeUndefined();
  });

  it("maps Space and Enter, and ignores other keys", () => {
    expect(keyIntent(press(" "), false)).toEqual({ type: "space" });
    expect(keyIntent(press("Enter"), false)).toEqual({ type: "enter" });
    expect(keyIntent(press("x"), false)).toBeUndefined();
  });
});
