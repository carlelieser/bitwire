import { describe, expect, it } from "vitest";

import { rank, score } from "./match";

describe("score", () => {
  it("matches letters in order, anywhere in the text", () => {
    expect(score("speed", "Set speed limit")).not.toBeNull();
    expect(score("stl", "Set speed limit")).not.toBeNull();
  });

  it("does not match letters out of order or missing", () => {
    expect(score("deeps", "Set speed limit")).toBeNull();
    expect(score("xyz", "Set speed limit")).toBeNull();
  });

  it("ignores case and spaces in the query", () => {
    expect(score("SPEED lim", "Set speed limit")).not.toBeNull();
  });

  it("scores a whole word above scattered letters", () => {
    expect(score("pause", "Pause all")).toBeGreaterThan(score("pause", "Play and use") ?? 0);
  });

  it("scores a match at the start of a word above one inside it", () => {
    expect(score("add", "Add download")).toBeGreaterThan(score("add", "Reload data") ?? 0);
  });
});

describe("rank", () => {
  const texts = (item: { label: string; aliases: string[] }) => [item.label, ...item.aliases];

  it("lists the best match first and drops the rest", () => {
    const items = [
      { label: "Restart engine", aliases: [] },
      { label: "Resume all", aliases: [] },
      { label: "Theme", aliases: [] },
    ];

    expect(rank(items, "resume", texts).map((item) => item.label)).toEqual(["Resume all"]);
    expect(rank(items, "re", texts).map((item) => item.label)).toEqual(["Restart engine", "Resume all"]);
  });

  it("finds an item by an alias", () => {
    const items = [{ label: "Go to Settings", aliases: ["preferences"] }];

    expect(rank(items, "prefs", texts)).toHaveLength(1);
  });
});
