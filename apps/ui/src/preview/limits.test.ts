import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { QUEUE_DEFAULT, QUEUE_NIGHT, QUEUE_WORK } from "./queues";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

describe("the fake engine's limits", () => {
  const start = (name: keyof typeof SCENARIOS = "all") => new FakeEngine(SCENARIOS[name], NOW);

  it("keeps the presets slowest first, each once", async () => {
    const view = await start().settingsPatch({ "limits.presets": ["10MB", "500KB", "5MB", "5000KB", "1MB"] });

    expect(view["limits.presets"]).toEqual(["500KB", "1MB", "5MB", "10MB"]);
  });

  it("refuses more than 8 presets, and a preset outside 1KB to 100GB or not a limit", async () => {
    const engine = start();
    const nine = ["1MB", "2MB", "3MB", "4MB", "5MB", "6MB", "7MB", "8MB", "9MB"];

    await expect(engine.settingsPatch({ "limits.presets": nine })).rejects.toMatchObject({ data: { kind: "invalid_input", field: "limits.presets", rule: { name: "tooManyPresets", max: 8 } } });
    await expect(engine.settingsPatch({ "limits.presets": ["999B"] })).rejects.toMatchObject({ data: { kind: "invalid_input", field: "limits.presets", rule: { name: "outOfRange", min: 1_000, max: 100_000_000_000 } } });
    await expect(engine.settingsPatch({ "limits.presets": ["fast"] })).rejects.toMatchObject({ data: { kind: "invalid_input", field: "limits.presets", rule: { name: "notARate" } } });
    expect((await engine.settingsGet())["limits.presets"]).toEqual(["1MB", "5MB", "10MB"]);
  });

  it("stores the download limit in the largest exact unit, and none for null or unlimited", async () => {
    const engine = start();

    expect((await engine.settingsPatch({ "limits.download": "1500000B" }))["limits.download"]).toBe("1500KB");
    expect((await engine.settingsPatch({ "limits.download": "unlimited" }))["limits.download"]).toBeUndefined();
    await engine.settingsPatch({ "limits.download": "5MB" });
    expect((await engine.settingsPatch({ "limits.download": null }))["limits.download"]).toBeUndefined();
    await expect(engine.settingsPatch({ "limits.download": "101GB" })).rejects.toMatchObject({ data: { kind: "invalid_input", field: "limits.download", rule: { name: "outOfRange", min: 1_000, max: 100_000_000_000 } } });
  });

  it("resets the limit and the presets to their defaults", async () => {
    const engine = start("limits-stored");

    const view = await engine.settingsReset({ keys: ["limits.download", "limits.presets"] });

    expect([view["limits.download"], view["limits.presets"]]).toEqual([undefined, ["1MB", "5MB", "10MB"]]);
    expect(view.sources["limits.download"]).toEqual({ layer: "default" });
  });

  it("refuses a change to a limit a variable sets", async () => {
    await expect(start("limits-variable").settingsPatch({ "limits.download": null })).rejects.toMatchObject({ message: "limits.download is set by BITWIRE_LIMITS_DOWNLOAD, which takes precedence" });
  });

  it("sets, changes, and removes a queue's limit, and refuses one out of range", async () => {
    const engine = start();

    const created = await engine.queueCreate({ name: "Slow", maxActive: 1, downloadLimit: 2_000_000 });
    expect(created.downloadLimit).toBe(2_000_000);
    expect((await engine.queueUpdate({ id: created.id, downloadLimit: 3_000_000 })).downloadLimit).toBe(3_000_000);
    expect((await engine.queueUpdate({ id: created.id, downloadLimit: null })).downloadLimit).toBeUndefined();
    await expect(engine.queueUpdate({ id: QUEUE_DEFAULT, downloadLimit: 999 })).rejects.toMatchObject({ data: { kind: "invalid_input", field: "downloadLimit", rule: { name: "outOfRange", min: 1_000, max: 100_000_000_000 } } });
    await expect(engine.queueCreate({ name: "Fast", maxActive: 1, downloadLimit: 100_000_000_001 })).rejects.toMatchObject({ data: { kind: "invalid_input", field: "downloadLimit" } });
  });

  it("starts two queues with limits of their own", async () => {
    const queues = (await start().queueList()).queues;

    expect(queues.filter((queue) => queue.downloadLimit !== undefined).map((queue) => [queue.id, queue.downloadLimit])).toEqual([
      [QUEUE_WORK, 5_000_000],
      [QUEUE_NIGHT, 1_500_000],
    ]);
  });
});
