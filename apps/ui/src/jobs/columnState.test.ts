import { describe, expect, it } from "vitest";

import { createColumnState } from "./columnState";
import { defaultLayout } from "./columns";

function storage(initial: Record<string, string> = {}) {
  const items = new Map(Object.entries(initial));
  return { getItem: (key: string) => items.get(key) ?? null, setItem: (key: string, value: string) => void items.set(key, value) };
}

describe("column state", () => {
  it("starts with the default columns", () => {
    const state = createColumnState(storage(), "all");

    expect(state.keys()).toEqual(defaultLayout().map((column) => column.key));
  });

  it("keeps a resize and a move for the next launch", () => {
    const kept = storage();
    const first = createColumnState(kept, "all");
    first.resize("name", 321);
    first.move("added", "name");

    const second = createColumnState(kept, "all");

    expect(second.keys()[0]).toBe("added");
    expect(second.widthOf("name")).toBe(321);
  });

  it("keeps each view's layout apart", () => {
    const kept = storage();
    createColumnState(kept, "all").move("added", "name");

    expect(createColumnState(kept, "queue").keys()[0]).toBe("name");
  });

  it.each(["{oops", JSON.stringify({ version: 0, columns: [] })])("starts with the defaults when the stored layout is %s", (stored) => {
    const state = createColumnState(storage({ "job-columns:all": stored }), "all");

    expect(state.keys()).toEqual(defaultLayout().map((column) => column.key));
  });

  it("shows only what fits, and gives the room back when the list grows", () => {
    const state = createColumnState(storage(), "all");
    state.setAvailable(600);
    expect(state.keys()).not.toContain("added");

    state.setAvailable(2000);
    expect(state.keys()).toContain("added");
  });

  it("previews a width without keeping it until the drag ends", () => {
    const kept = storage();
    const state = createColumnState(kept, "all");
    state.preview("name", 400);

    expect(state.template().startsWith("400px")).toBe(true);
    expect(kept.getItem("job-columns:all")).toBeNull();

    state.cancel();
    expect(state.template().startsWith("200px")).toBe(true);
  });
});
