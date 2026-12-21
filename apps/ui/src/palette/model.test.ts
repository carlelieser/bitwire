import { describe, expect, it } from "vitest";

import { type Item, results, type Sources } from "./model";

const item = (id: string, group: Item["group"], label: string, aliases: string[] = []): Item => ({ id, group, label, aliases, run: () => undefined });

const sources: Sources = {
  selection: [item("selection:pause", "Selection", "Pause")],
  goTo: [item("go:paused", "Go to", "Go to Paused")],
  commands: [item("add", "Commands", "Add download"), item("pause-all", "Commands", "Pause all"), item("restart-engine", "Commands", "Restart engine")],
  downloads: (query) => (query === "pau" ? [item("job:1", "Downloads", "pause-video.mp4")] : []),
  addLink: (url) => item("add-link", "Top", `Add ${url}`),
};

const ids = (query: string, recent: string[] = []) => results(query, sources, recent).map((found) => found.id);

describe("results", () => {
  it("lists every command for an empty query", () => {
    expect(ids("  ")).toEqual(["add", "pause-all", "restart-engine"]);
  });

  it("lists recent commands first, each once", () => {
    const found = results("", sources, ["restart-engine", "gone"]);

    expect(found.map((entry) => [entry.id, entry.group])).toEqual([
      ["restart-engine", "Recent"],
      ["add", "Commands"],
      ["pause-all", "Commands"],
    ]);
  });

  it("orders the groups as Selection, Downloads, Go to, Commands", () => {
    expect(ids("pau")).toEqual(["selection:pause", "job:1", "go:paused", "pause-all"]);
  });

  it("puts Add first for a link", () => {
    expect(ids("https://example.com/file.zip")[0]).toBe("add-link");
    expect(results("https://example.com/file.zip", sources, [])[0]?.label).toBe("Add https://example.com/file.zip");
  });

  it("does not offer Add for text that is not a link", () => {
    expect(ids("example.com/file.zip")).not.toContain("add-link");
    expect(ids("add")).not.toContain("add-link");
  });

  it("lists nothing when nothing matches", () => {
    expect(ids("zzzz")).toEqual([]);
  });
});
