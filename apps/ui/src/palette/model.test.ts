import { describe, expect, it } from "vitest";

import { type Item, results, type Sources } from "./model";

const item = (id: string, group: Item["group"], label: string, aliases: string[] = []): Item => ({ id, group, label, aliases, run: () => undefined });

const sources: Sources = {
  selection: [item("selection:pause", "Selection", "Pause")],
  goTo: [item("go:paused", "Go to", "Go to Paused")],
  commands: [item("add", "Commands", "Add download"), item("pause-all", "Commands", "Pause all"), item("restart-engine", "Commands", "Restart engine")],
  findDownloads: () => Promise.resolve([]),
  addLink: (url) => item("add-link", "Top", `Add ${url}`),
  speedLimit: (rate) => item(`limit:${rate ?? "off"}`, "Top", rate === null ? "Remove speed limit" : `Set speed limit to ${rate}`),
  searchDownloads: (query) => item("search-downloads", "Top", `Search downloads for '${query}'`),
};

const pauseVideo = [item("job:1", "Downloads", "pause-video.mp4")];
const ids = (query: string, recent: string[] = []) => results(query, sources, recent, query === "pau" ? pauseVideo : []).map((found) => found.id);

describe("results", () => {
  it("lists every command for an empty query", () => {
    expect(ids("  ")).toEqual(["add", "pause-all", "restart-engine"]);
  });

  it("lists recent commands first, each once", () => {
    const found = results("", sources, ["restart-engine", "gone"], []);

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
    expect(results("https://example.com/file.zip", sources, [], [])[0]?.label).toBe("Add https://example.com/file.zip");
  });

  it("does not offer Add for text that is not a link", () => {
    expect(ids("example.com/file.zip")).not.toContain("add-link");
    expect(ids("add")).not.toContain("add-link");
  });

  it.each([
    ["limit 5", "limit:5000000"],
    ["limit 500k", "limit:500000"],
    ["LIMIT 1.5 MB/s", "limit:1500000"],
    ["limit off", "limit:off"],
  ])("puts the limit first for %j", (query, id) => {
    expect(ids(query)[0]).toBe(id);
  });

  it.each(["limit", "limit fast", "limits 5", "limit 5 5"])("reads %j as no limit", (query) => {
    expect(ids(query).filter((id) => id.startsWith("limit:"))).toEqual([]);
  });

  it("lists a limit once when a command for it matches too", () => {
    const withLimit: Sources = { ...sources, commands: [...sources.commands, item("limit:5000000", "Commands", "Set speed limit to 5 MB/s")] };

    expect(results("limit 5", withLimit, [], []).map((found) => found.id).filter((id) => id === "limit:5000000")).toHaveLength(1);
  });

  it("offers the one search row, with the trimmed text, when nothing matches", () => {
    expect(ids("zzzz")).toEqual(["search-downloads"]);
    expect(results("  zzzz ", sources, [], [])[0]?.label).toBe("Search downloads for 'zzzz'");
  });

  it("takes a query of nothing a person can see as empty, as the search field does", () => {
    for (const text of ["\u200b", "  \u200b\u200c\u200d\u2060\ufeff ", "\u00ad\u3000"]) {
      expect(ids(text)).toEqual(ids(""));
      expect(ids(text)).not.toContain("search-downloads");
    }
  });

  it("offers no search row when anything matches, or for an empty query", () => {
    expect(ids("pau")).not.toContain("search-downloads");
    expect(ids("https://example.com/file.zip")).not.toContain("search-downloads");
    expect(ids("")).not.toContain("search-downloads");
  });
});
