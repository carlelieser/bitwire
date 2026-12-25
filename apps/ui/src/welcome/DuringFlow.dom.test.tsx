// What asks for the main window while the welcome flow is open waits for the
// flow to end and is carried out then (P-103, P-109).

import { fireEvent, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { RECONNECT_DELAYS_MS } from "../engine/reconnect";
import { SCENARIOS } from "../preview/scenario";
import { firstRunSettings } from "../preview/welcomeSettings";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const skipSetup = async () => {
  await person().click(screen.getByRole("button", { name: "Skip setup" }));
  await settleReads();
};
const settingsShortcut = () => fireEvent.keyDown(document, { key: ",", ctrlKey: true, metaKey: true });
const lastView = (calls: string[]) => calls.filter((call) => call.startsWith("viewShown ")).at(-1);
/** A first run over an engine that has downloads, so a job can be shown. */
const WITH_JOBS = { ...SCENARIOS.all, settings: firstRunSettings, leftOver: null };

describe("a request for a view during the flow", () => {
  it("is carried out when the flow ends", async () => {
    const { showView, shellCalls } = await mountMainWindow(SCENARIOS.welcome);
    showView("state:failed");
    expect(lastView(shellCalls)).toBeUndefined();

    await skipSetup();

    expect(lastView(shellCalls)).toBe("viewShown state:failed");
  });

  it("keeps the latest of several", async () => {
    const { showView, shellCalls } = await mountMainWindow(SCENARIOS.welcome);
    showView("state:failed");
    showView("state:paused");

    await skipSetup();

    expect(lastView(shellCalls)).toBe("viewShown state:paused");
  });

  it("is not made again at a later start of the list", async () => {
    const { showView, shellCalls, reconnect } = await mountMainWindow(SCENARIOS.welcome);
    showView("state:failed");
    await skipSetup();
    await person().click(screen.getByRole("button", { name: /^All/ }));
    await settleReads();

    await reconnect();

    expect(lastView(shellCalls)).toBe("viewShown all");
  });
});

describe("a request for a view during the flow, across Start failed and Restart engine", () => {
  it("is still carried out when the flow ends", async () => {
    const connection = { kind: "drops", afterMs: 1_000, recoversOn: RECONNECT_DELAYS_MS.length + 1 } as const;
    const { showView, shellCalls } = await mountMainWindow({ ...SCENARIOS.welcome, connection });
    showView("state:failed");
    await vi.advanceTimersByTimeAsync(1_100 + RECONNECT_DELAYS_MS.reduce((sum, delay) => sum + delay, 0));
    expect(screen.getByRole("heading", { level: 1, name: "Bitwire couldn't start the engine." })).toBeTruthy();
    expect(screen.queryByRole("heading", { name: "Welcome to Bitwire" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Restart engine" }));
    await settleReads();

    await skipSetup();

    expect(lastView(shellCalls)).toBe("viewShown state:failed");
  });
});

describe("a request for a download during the flow", () => {
  it("is carried out when the flow ends, and not before", async () => {
    const { engine, showJob } = await mountMainWindow(WITH_JOBS);
    const [job] = (await engine.jobList({ limit: 1 })).jobs;
    const list = vi.spyOn(engine, "jobList");
    showJob(job?.id ?? "");
    await settleReads();
    expect(list).not.toHaveBeenCalledWith(expect.objectContaining({ ids: [job?.id] }));

    await skipSetup();

    expect(list).toHaveBeenCalledWith(expect.objectContaining({ ids: [job?.id] }));
  });
});

describe("a request for a download while the main window shows", () => {
  it("is not made again when the list starts over after a reconnect", async () => {
    const { engine, showJob, reconnect } = await mountMainWindow(SCENARIOS.all);
    const [job] = (await engine.jobList({ limit: 1 })).jobs;
    const list = vi.spyOn(engine, "jobList");
    const asked = () => list.mock.calls.filter(([params]) => params?.ids?.[0] === job?.id).length;

    showJob(job?.id ?? "");
    await settleReads();
    expect(asked()).toBe(1);
    await reconnect();
    await settleReads();

    expect(asked()).toBe(1);
  });
});

describe("the settings shortcut", () => {
  it("opens the settings after the flow, once", async () => {
    const { settingsOpened } = await mountMainWindow(SCENARIOS.welcome);

    settingsShortcut();
    settingsShortcut();
    await settleReads();
    expect(settingsOpened).toEqual([]);
    await skipSetup();

    expect(settingsOpened).toEqual([[undefined, "shortcut"]]);
  });

  it("opens the settings at once when the main window shows", async () => {
    const { settingsOpened } = await mountMainWindow(SCENARIOS.all);

    settingsShortcut();
    await settleReads();

    expect(settingsOpened).toEqual([[undefined, "shortcut"]]);
  });
});
