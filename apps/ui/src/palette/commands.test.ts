import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { menuGroups } from "../jobs/actions";
import type { Row } from "../jobs/table";
import { DEFAULTS } from "../settings/client";
import { jobCounts } from "../preview/fakeCounts";
import { countsFromResult } from "../sidebar/counts";
import { type Actions, buildSources, DOWNLOAD_MATCHES, type PaletteContext } from "./commands";

const job = (id: string, state: JobView["state"], name = `${id}.bin`): JobView => ({ id, state, name, queue: "q1" }) as JobView;
const row = (view: JobView): Row => ({ job: view, speed: 0, connections: 0, revision: 0 });

function context(jobs: JobView[], changes: Partial<PaletteContext> = {}) {
  const calls: unknown[][] = [];
  const record = (name: string) => (...args: unknown[]) => void calls.push([name, ...args]);
  const recordAsync = (name: string) => (...args: unknown[]) => (calls.push([name, ...args]), Promise.resolve());
  const actions: Actions = {
    jobAction: record("jobAction"),
    showJob: record("showJob"),
    showView: record("showView"),
    openSettings: recordAsync("openSettings"),
    add: record("add"),
    searchDownloads: record("searchDownloads"),
    findDownloads: (query, limit) => (calls.push(["findDownloads", query, limit]), Promise.resolve(jobs.filter((entry) => entry.name.includes(query)).slice(0, limit))),
    pauseAll: recordAsync("pauseAll"),
    resumeAll: recordAsync("resumeAll"),
    patchSettings: record("patchSettings"),
    restartEngine: record("restartEngine"),
    checkForUpdates: recordAsync("checkForUpdates"),
    setSpeedLimit: recordAsync("setSpeedLimit"),
  };
  const built: PaletteContext = {
    isDimmed: false,
    isMac: true,
    selection: [],
    queueNames: new Map([["q1", "Default"]]),
    categoryNames: new Map([["audio", "Audio"]]),
    counts: countsFromResult(jobCounts(jobs)),
    settings: DEFAULTS,
    speedLimit: { current: null, presets: [1_000_000, 5_000_000, 10_000_000] },
    actions,
    ...changes,
  };
  return { built, calls };
}

const labels = (items: readonly { label: string }[]) => items.map((entry) => entry.label);
const find = (items: readonly { id: string; run: () => void }[], id: string) => items.find((entry) => entry.id === id);

describe("commands", () => {
  it("offers the spec's commands that exist, with shortcuts for Add download", () => {
    const { built } = context([]);

    const commands = buildSources(built).commands;

    expect(labels(commands)).toEqual(expect.arrayContaining(["Add download", "Restart engine", "Check for updates", "Theme: Light", "Theme: Dark", "Density: Compact"]));
    expect(commands.find((entry) => entry.id === "add")?.hint).toBe("⌘N");
  });

  it("leaves out the theme and density already chosen", () => {
    const { built } = context([]);

    const commands = labels(buildSources(built).commands);

    expect(commands).not.toContain("Theme: System");
    expect(commands).not.toContain("Density: Comfortable");
  });

  it("offers Pause all for running jobs and Resume all for paused ones, and neither for none", () => {
    expect(labels(buildSources(context([job("a", "active")]).built).commands)).toContain("Pause all");
    expect(labels(buildSources(context([job("a", "active")]).built).commands)).not.toContain("Resume all");
    expect(labels(buildSources(context([job("a", "paused")]).built).commands)).toContain("Resume all");
    expect(labels(buildSources(context([job("a", "paused")]).built).commands)).not.toContain("Pause all");
    expect(labels(buildSources(context([job("a", "complete")]).built).commands)).not.toContain("Pause all");
  });

  it("leaves out Pause all while the engine is away", () => {
    const { built } = context([job("a", "active")], { isDimmed: true });

    expect(labels(buildSources(built).commands)).not.toContain("Pause all");
  });

  it("runs each command through the window's action", () => {
    const { built, calls } = context([job("a", "active")]);
    const commands = buildSources(built).commands;

    find(commands, "add")?.run();
    find(commands, "pause-all")?.run();
    find(commands, "theme:dark")?.run();
    find(commands, "density:compact")?.run();
    find(commands, "restart-engine")?.run();
    find(commands, "check-for-updates")?.run();

    expect(calls).toEqual([["add", ""], ["pauseAll"], ["patchSettings", { theme: "dark" }], ["patchSettings", { density: "compact" }], ["restartEngine"], ["checkForUpdates"]]);
  });
});

describe("go to", () => {
  it("lists every sidebar view, the queues, and the settings with each section", () => {
    const goTo = labels(buildSources(context([]).built).goTo);

    expect(goTo).toEqual(expect.arrayContaining(["Go to All", "Go to Downloading", "Go to Failed", "Go to Default", "Go to Audio", "Go to Settings", "Go to Settings: Appearance"]));
  });

  it("opens a view, and a settings section", () => {
    const { built, calls } = context([]);
    const goTo = buildSources(built).goTo;

    find(goTo, "go:failed")?.run();
    find(goTo, "go:queue:q1")?.run();
    find(goTo, "go:category:audio")?.run();
    find(goTo, "go:settings:appearance")?.run();
    find(goTo, "go:settings")?.run();

    expect(calls).toEqual([["showView", { kind: "state", state: "failed" }], ["showView", { kind: "queue", id: "q1" }], ["showView", { kind: "category", id: "audio" }], ["openSettings", "appearance"], ["openSettings"]]);
  });

  it("tells rows apart that would read the same: a queue and a category with one name, or one named like a state", () => {
    const { built, calls } = context([], { queueNames: new Map([["q1", "Default"], ["q2", "Work"]]), categoryNames: new Map([["work", "Work"], ["failed", "Failed"], ["audio", "Audio"]]) });

    const goTo = buildSources(built).goTo;

    expect(labels(goTo).filter((label) => /Work|Failed|Audio/.test(label))).toEqual(["Go to Failed — state", "Go to Work — queue", "Go to Work — category", "Go to Failed — category", "Go to Audio"]);
    find(goTo, "go:queue:q2")?.run();
    find(goTo, "go:category:work")?.run();
    expect(calls).toEqual([["showView", { kind: "queue", id: "q2" }], ["showView", { kind: "category", id: "work" }]]);
    expect(goTo.find((entry) => entry.id === "go:category:work")?.aliases).toEqual(["Work"]);
  });
});

describe("selection", () => {
  it("lists the context menu's actions for the selected jobs, and runs them on those jobs", () => {
    const rows = [row(job("a", "active")), row(job("b", "active"))];
    const { built, calls } = context([], { selection: menuGroups(rows) });

    const selection = buildSources(built).selection;
    find(selection, "selection:pause")?.run();

    expect(labels(selection)).toContain("Pause");
    expect(calls).toEqual([["jobAction", "pause", ["a", "b"]]]);
  });

  it("lists Move to queue once per queue the jobs can go to", () => {
    const rows = [row(job("a", "active"))];
    const { built, calls } = context([], { selection: menuGroups(rows, false, [{ id: "q1", name: "Default" }, { id: "q2", name: "Work" }]) });

    const selection = buildSources(built).selection;
    find(selection, "selection:moveToQueue:q2")?.run();

    expect(labels(selection)).toContain("Move to queue: Work");
    expect(labels(selection)).not.toContain("Move to queue: Default");
    expect(calls).toEqual([["jobAction", "moveToQueue", ["a"], "q2"]]);
  });

  it("lists nothing when no jobs are selected", () => {
    expect(buildSources(context([]).built).selection).toEqual([]);
  });
});

describe("downloads", () => {
  it("asks the engine for at most five jobs and shows the chosen one", async () => {
    const jobs = Array.from({ length: DOWNLOAD_MATCHES + 2 }, (_, index) => job(`j${index}`, "active", `ubuntu-${index}.iso`));
    const { built, calls } = context([...jobs, job("other", "active", "notes.txt")]);

    const found = await buildSources(built).findDownloads("ubuntu");
    found[0]?.run();

    expect(calls[0]).toEqual(["findDownloads", "ubuntu", DOWNLOAD_MATCHES]);
    expect(labels(found)).toEqual(jobs.slice(0, DOWNLOAD_MATCHES).map((entry) => entry.name));
    expect(calls[1]).toEqual(["showJob", "j0"]);
  });

  it("asks nothing while the engine is away, and offers a note that cannot be chosen in the group's place", async () => {
    const { built, calls } = context([job("a", "active", "ubuntu.iso")], { isDimmed: true });
    const sources = buildSources(built);

    expect(await sources.findDownloads("ubuntu")).toEqual([]);

    expect(calls).toEqual([]);
    expect(sources.downloadsAway).toMatchObject({ group: "Downloads", label: "Downloads can't be searched while Bitwire's engine is disconnected.", isDisabled: true });
  });

  it("offers no away note while the engine is there", () => {
    expect(buildSources(context([]).built).downloadsAway).toBeUndefined();
  });

  it("turns a refused read into a note that cannot be chosen, naming the reason", async () => {
    const { built } = context([], { actions: { ...context([]).built.actions, findDownloads: () => Promise.reject(new Error("The search is too long.")) } });

    const found = await buildSources(built).findDownloads("x");

    expect(found).toHaveLength(1);
    expect(found[0]).toMatchObject({ group: "Downloads", label: "Bitwire couldn't search your downloads: The search is too long.", isDisabled: true });
  });
});

describe("add link", () => {
  it("adds the link that was typed", () => {
    const { built, calls } = context([]);

    buildSources(built).addLink("https://example.com/a.zip").run();

    expect(calls).toEqual([["add", "https://example.com/a.zip"]]);
  });
});

describe("search downloads", () => {
  it("fills the search field with the text typed", () => {
    const { built, calls } = context([]);

    const row = buildSources(built).searchDownloads("ubuntu iso");

    expect(row.label).toBe("Search downloads for 'ubuntu iso'");
    row.run();
    expect(calls).toEqual([["searchDownloads", "ubuntu iso"]]);
  });
});

describe("speed limit", () => {
  const limited = (current: number | null | undefined, changes: Partial<PaletteContext> = {}) => context([], { speedLimit: { current, presets: [1_000_000, 5_000_000] }, ...changes });

  it("sets the limit to Unlimited or each preset, leaving out the one in effect", () => {
    expect(labels(buildSources(limited(null).built).commands).filter((label) => label.startsWith("Set speed limit"))).toEqual(["Set speed limit to 1 MB/s", "Set speed limit to 5 MB/s"]);
    expect(labels(buildSources(limited(5_000_000).built).commands).filter((label) => label.startsWith("Set speed limit"))).toEqual(["Set speed limit to Unlimited", "Set speed limit to 1 MB/s"]);
  });

  it("asks the engine for the limit of the item chosen", () => {
    const { built, calls } = limited(null);

    find(buildSources(built).commands, "limit:5000000")?.run();
    find(buildSources(limited(5_000_000).built).commands, "limit:off")?.run();

    expect(calls).toEqual([["setSpeedLimit", 5_000_000]]);
  });

  it("offers nothing while the limit is unknown or the engine is away", () => {
    expect(labels(buildSources(limited(undefined).built).commands).join()).not.toContain("speed limit");
    expect(labels(buildSources(limited(null, { isDimmed: true }).built).commands).join()).not.toContain("speed limit");
    expect(buildSources(limited(undefined).built).speedLimit(5_000_000)).toBeUndefined();
  });

  it("words a typed limit, and removing it", () => {
    const sources = buildSources(limited(null).built);

    expect(sources.speedLimit(5_000_000)?.label).toBe("Set speed limit to 5 MB/s");
    expect(sources.speedLimit(500_000)?.label).toBe("Set speed limit to 500 KB/s");
    expect(sources.speedLimit(null)?.label).toBe("Remove speed limit");
  });

  it("sets the typed limit when chosen", () => {
    const { built, calls } = limited(null);

    const [typedLimit, typedNone] = [buildSources(built).speedLimit(500_000), buildSources(built).speedLimit(null)];
    typedLimit?.run();
    typedNone?.run();

    expect(calls).toEqual([["setSpeedLimit", 500_000], ["setSpeedLimit", null]]);
  });
});
