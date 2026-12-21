import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { createColumnState } from "./columnState";
import { defaultLayout, isShown, shownColumns } from "./columns";

function storage(initial: Record<string, string> = {}) {
  const items = new Map(Object.entries(initial));
  return { getItem: (key: string) => items.get(key) ?? null, setItem: (key: string, value: string) => void items.set(key, value) };
}

describe("column state", () => {
  it("starts with the default columns", () => {
    const state = createColumnState(storage(), () => "all");

    expect(state.keys()).toEqual(shownColumns(defaultLayout()).map((column) => column.key));
  });

  it("keeps a resize and a move for the next launch", () => {
    const kept = storage();
    const first = createColumnState(kept, () => "all");
    first.resize("name", 321);
    first.move("added", "name");

    const second = createColumnState(kept, () => "all");

    expect(second.keys()[0]).toBe("added");
    expect(second.widthOf("name")).toBe(321);
  });

  it("keeps each view's layout apart", () => {
    const kept = storage();
    createColumnState(kept, () => "all").move("added", "name");

    expect(createColumnState(kept, () => "queue").keys()[0]).toBe("name");
  });

  it("switches to the layout of the view chosen, and back", () => {
    const kept = storage();
    createRoot((dispose) => {
      const [view, setView] = createSignal("all");
      const state = createColumnState(kept, view);
      state.move("added", "name");

      setView("state:failed");
      expect(state.keys()[0]).toBe("name");
      state.resize("name", 333);

      setView("all");
      expect(state.keys()[0]).toBe("added");
      expect(state.widthOf("name")).not.toBe(333);
      setView("state:failed");
      expect(state.widthOf("name")).toBe(333);
      expect(kept.getItem("job-columns:state:failed")).not.toBeNull();
      dispose();
    });
  });

  it.each(["{oops", JSON.stringify({ version: 0, columns: [] })])("starts with the defaults when the stored layout is %s", (stored) => {
    const state = createColumnState(storage({ "job-columns:all": stored }), () => "all");

    expect(state.keys()).toEqual(shownColumns(defaultLayout()).map((column) => column.key));
  });

  it("shows only what fits, and gives the room back when the list grows", () => {
    const state = createColumnState(storage(), () => "all");
    state.setAvailable(600);
    expect(state.keys()).not.toContain("added");

    state.setAvailable(2000);
    expect(state.keys()).toContain("added");
  });

  it("previews a width without keeping it until the drag ends", () => {
    const kept = storage();
    const state = createColumnState(kept, () => "all");
    state.preview("name", 400);

    expect(state.template().startsWith("400px")).toBe(true);
    expect(kept.getItem("job-columns:all")).toBeNull();

    state.cancel();
    expect(state.template().startsWith("200px")).toBe(true);
  });

  it("hides and shows a column, and keeps that for the next launch", () => {
    const kept = storage();
    const first = createColumnState(kept, () => "all");
    first.toggle("speed");
    first.toggle("connections");

    expect(first.keys()).not.toContain("speed");
    expect(first.keys()).toContain("connections");
    const second = createColumnState(kept, () => "all");
    expect(second.keys()).not.toContain("speed");
    expect(second.keys()).toContain("connections");
  });

  it("keeps each view's hidden columns apart", () => {
    const kept = storage();
    createColumnState(kept, () => "all").toggle("speed");

    expect(createColumnState(kept, () => "failed").keys()).toContain("speed");
  });

  it("shows the hidden columns of the view chosen when the view changes", () => {
    const kept = storage();
    createRoot((dispose) => {
      const [view, setView] = createSignal("all");
      const state = createColumnState(kept, view);
      state.toggle("speed");
      expect(state.keys()).not.toContain("speed");

      setView("state:failed");
      expect(state.keys()).toContain("speed");
      state.toggle("connections");

      setView("all");
      expect(state.keys()).not.toContain("speed");
      expect(state.keys()).not.toContain("connections");
      dispose();
    });
  });

  it("never hides Name", () => {
    const state = createColumnState(storage(), () => "all");
    state.toggle("name");

    expect(state.keys()).toContain("name");
  });

  it("resets order, widths, and hidden columns to the defaults, and keeps that", () => {
    const kept = storage();
    const state = createColumnState(kept, () => "all");
    state.move("added", "name");
    state.resize("size", 120);
    state.toggle("speed");
    state.toggle("connections");
    state.reset();

    expect(state.keys()).toEqual(shownColumns(defaultLayout()).map((column) => column.key));
    expect(state.widthOf("size")).toBe(defaultLayout().find((column) => column.key === "size")?.width);
    expect(isShown(createColumnState(kept, () => "all").layout(), "connections")).toBe(false);
    expect(createColumnState(kept, () => "all").keys()).toContain("speed");
  });

  it("resets only the view it is for", () => {
    const kept = storage();
    createColumnState(kept, () => "failed").toggle("speed");
    createColumnState(kept, () => "all").reset();

    expect(createColumnState(kept, () => "failed").keys()).not.toContain("speed");
  });
});
