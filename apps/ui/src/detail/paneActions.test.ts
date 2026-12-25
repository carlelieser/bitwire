import { describe, expect, it } from "vitest";

import { fitCount, overflowGroups, paneParts } from "./paneActions";

const item = (id: string) => ({ id, label: id });

describe("paneParts", () => {
  it("lists the items in order with their groups, and sets the note apart", () => {
    const parts = paneParts([[item("a"), item("b")], [item("c"), { id: "n", label: "note", isNote: true }], [item("d")]]);

    expect(parts.actions.map((entry) => [entry.item.id, entry.group])).toEqual([["a", 0], ["b", 0], ["c", 1], ["d", 2]]);
    expect(parts.note?.id).toBe("n");
  });
});

describe("fitCount", () => {
  it("keeps every button when all fit, with no room kept for More", () => {
    expect(fitCount([50, 50, 50], 160, 40, 5)).toBe(3);
  });

  it("leaves out the last buttons that would crowd More", () => {
    expect(fitCount([50, 50, 50], 150, 40, 5)).toBe(2);
    expect(fitCount([50, 50, 50], 99, 40, 5)).toBe(1);
  });

  it("leaves only More when no button fits beside it", () => {
    expect(fitCount([50, 50], 60, 40, 5)).toBe(0);
  });
});

describe("overflowGroups", () => {
  it("keeps the groups of what does not fit", () => {
    const { actions } = paneParts([[item("a"), item("b")], [item("c")], [item("d")]]);

    expect(overflowGroups(actions, 1).map((group) => group.map((entry) => entry.id))).toEqual([["b"], ["c"], ["d"]]);
    expect(overflowGroups(actions, 4)).toEqual([]);
  });
});
