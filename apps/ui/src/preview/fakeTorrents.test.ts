import { describe, expect, it } from "vitest";

import { engineData } from "../engine/errors";
import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const MAGNET = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";

describe("the fake engine's torrent gate", () => {
  it("refuses a call with torrent inputs as a whole, naming each, and adds nothing", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);
    const before = (await fake.jobList({})).total;

    const refusal = await fake.jobAdd({ inputs: [MAGNET, "https://example.com/a.zip", { input: "/data/Album.TORRENT" }] }).catch((error: unknown) => error);

    expect(engineData(refusal)).toEqual({ kind: "invalid_input", detail: "torrents_unavailable", inputs: [0, 2] });
    expect((await fake.jobList({})).total).toBe(before);
  });

  it("adds a call without torrent inputs as before", async () => {
    const fake = new FakeEngine(SCENARIOS.empty, NOW);

    const added = await fake.jobAdd({ inputs: ["https://example.com/a.zip"] });

    expect(added.jobs).toHaveLength(1);
  });
});
