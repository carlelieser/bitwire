import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { menuGroups } from "../jobs/actions";
import type { Row } from "../jobs/table";
import { DEFAULTS } from "../settings/client";
import { countJobs } from "../sidebar/counts";
import { type Actions, buildSources, DOWNLOAD_MATCHES, type PaletteContext } from "./commands";

const job = (id: string, state: JobView["state"], name = `${id}.bin`): JobView => ({ id, state, name, queue: "q1" }) as JobView;
const row = (view: JobView): Row => ({ job: view, speed: 0, connections: 0 });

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
    pauseAll: recordAsync("pauseAll"),
    resumeAll: recordAsync("resumeAll"),
    patchSettings: record("patchSettings"),
    restartEngine: record("restartEngine"),
    checkForUpdates: recordAsync("checkForUpdates"),
  };
  const built: PaletteContext = {
    isDimmed: false,
    isMac: true,
    selection: [],
    queueNames: new Map([["q1", "Default"]]),
    counts: countJobs(jobs),
    jobs: () => jobs,
    settings: DEFAULTS,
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

    expect(goTo).toEqual(expect.arrayContaining(["Go to All", "Go to Downloading", "Go to Failed", "Go to Default", "Go to Settings", "Go to Settings: Appearance"]));
  });

  it("opens a view, and a settings section", () => {
    const { built, calls } = context([]);
    const goTo = buildSources(built).goTo;

    find(goTo, "go:failed")?.run();
    find(goTo, "go:queue:q1")?.run();
    find(goTo, "go:settings:appearance")?.run();
    find(goTo, "go:settings")?.run();

    expect(calls).toEqual([["showView", { kind: "state", state: "failed" }], ["showView", { kind: "queue", id: "q1" }], ["openSettings", "appearance"], ["openSettings"]]);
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
  it("lists jobs whose names match, at most five, and shows the chosen one", () => {
    const jobs = Array.from({ length: DOWNLOAD_MATCHES + 2 }, (_, index) => job(`j${index}`, "active", `ubuntu-${index}.iso`));
    const { built, calls } = context([...jobs, job("other", "active", "notes.txt")]);

    const found = buildSources(built).downloads("ubuntu");
    found[0]?.run();

    expect(found).toHaveLength(DOWNLOAD_MATCHES);
    expect(labels(found)).not.toContain("notes.txt");
    expect(calls).toEqual([["showJob", "j0"]]);
  });
});

describe("add link", () => {
  it("adds the link that was typed", () => {
    const { built, calls } = context([]);

    buildSources(built).addLink("https://example.com/a.zip").run();

    expect(calls).toEqual([["add", "https://example.com/a.zip"]]);
  });
});
