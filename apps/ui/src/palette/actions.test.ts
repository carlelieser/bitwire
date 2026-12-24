import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { EngineError } from "../engine/errors";
import type { EngineApi } from "../engine/rpc.gen";
import { paletteActions } from "./actions";

function setup(api: Partial<EngineApi>, shell: { openSettings?: (section?: string) => Promise<void>; checkForUpdate?: () => Promise<void> } = {}) {
  const queue = new ToastQueue();
  const patches: unknown[] = [];
  const actions = paletteActions({
    api: api as EngineApi,
    shell: { openSettings: () => Promise.resolve(), checkForUpdate: () => Promise.resolve(), ...shell },
    client: { patch: (changes) => void patches.push(changes) },
    queue,
    window: { jobAction: () => undefined, showJob: () => undefined, showView: () => undefined, add: () => undefined, searchDownloads: () => undefined, restartEngine: () => undefined },
  });
  return { actions, queue, patches };
}

describe("paletteActions", () => {
  it("reads the engine's matches for the typed text", async () => {
    const reads: unknown[] = [];
    const { actions } = setup({ jobList: (params: unknown) => (reads.push(params), Promise.resolve({ jobs: [{ id: "j1", name: "ubuntu.iso" }] })) } as unknown as Partial<EngineApi>);

    const found = await actions.findDownloads("ubuntu", 5);

    expect(reads).toEqual([{ query: "ubuntu", limit: 5 }]);
    expect(found.map((entry) => entry.id)).toEqual(["j1"]);
  });

  it("leaves the group out and says why when the engine refuses the read", async () => {
    const { actions, queue } = setup({ jobList: () => Promise.reject(new Error("The search is too long.")) } as unknown as Partial<EngineApi>);

    expect(await actions.findDownloads("x", 5)).toEqual([]);

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't search your downloads: The search is too long."]);
  });

  it("pauses and resumes everything through the engine", async () => {
    const calls: string[] = [];
    const { actions, queue } = setup({
      enginePauseAll: () => (calls.push("pause"), Promise.resolve({ jobs: [] })),
      engineResumeAll: () => (calls.push("resume"), Promise.resolve({ jobs: [] })),
    } as unknown as Partial<EngineApi>);

    await actions.pauseAll();
    await actions.resumeAll();

    expect(calls).toEqual(["pause", "resume"]);
    expect(queue.items).toHaveLength(0);
  });

  it("says why pausing failed", async () => {
    const { actions, queue } = setup({ enginePauseAll: () => Promise.reject(new Error("the engine is busy.")) } as unknown as Partial<EngineApi>);

    await actions.pauseAll();

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't pause the downloads: the engine is busy."]);
  });

  it("says why an update check failed", async () => {
    const { actions, queue } = setup({}, { checkForUpdate: () => Promise.reject("The update server did not answer.") });

    await actions.checkForUpdates();

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't check for updates: The update server did not answer."]);
  });

  it("opens the settings at a section, and changes client settings", async () => {
    const opened: (string | undefined)[] = [];
    const { actions, patches } = setup({}, { openSettings: (section) => (opened.push(section), Promise.resolve()) });

    await actions.openSettings("appearance");
    await actions.openSettings();
    actions.patchSettings({ theme: "dark" });

    expect(opened).toEqual(["appearance", undefined]);
    expect(patches).toEqual([{ theme: "dark" }]);
  });

  it("asks the engine for a speed limit, or for none", async () => {
    const sent: unknown[] = [];
    const { actions, queue } = setup({ engineSetLimits: (params: unknown) => (sent.push(params), Promise.resolve({})) } as unknown as Partial<EngineApi>);

    await actions.setSpeedLimit(5_000_000);
    await actions.setSpeedLimit(null);

    expect(sent).toEqual([{ download: 5_000_000 }, { download: null }]);
    expect(queue.items).toHaveLength(0);
  });

  it("says why the engine refused a speed limit it gave no rule for, in its words", async () => {
    const { actions, queue } = setup({ engineSetLimits: () => Promise.reject(new Error("limits.download is set by BITWIRE_LIMITS_DOWNLOAD.")) } as unknown as Partial<EngineApi>);

    await actions.setSpeedLimit(5_000_000);

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't set the speed limit: limits.download is set by BITWIRE_LIMITS_DOWNLOAD."]);
  });

  it("words a speed limit the policy fixes from its layer, not the engine's text", async () => {
    const refusal = new EngineError({ code: 1104, message: "engine text", data: { kind: "invalid_input", locked: { key: "limits.download", layer: "policy" } } });
    const { actions, queue } = setup({ engineSetLimits: () => Promise.reject(refusal) } as unknown as Partial<EngineApi>);

    await actions.setSpeedLimit(5_000_000);

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't set the speed limit: Set by your organization's policy."]);
  });

  it("words a refused speed limit from the rule it broke", async () => {
    const refusal = new EngineError({ code: 1104, message: "engine text", data: { kind: "invalid_input", field: "download", rule: { name: "notARate" } } });
    const { actions, queue } = setup({ engineSetLimits: () => Promise.reject(refusal) } as unknown as Partial<EngineApi>);

    await actions.setSpeedLimit(5_000_000);

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't set the speed limit: Enter a speed such as 5 or 500k."]);
  });
});
