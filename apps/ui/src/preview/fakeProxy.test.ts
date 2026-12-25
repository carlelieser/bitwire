import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const start = () => new FakeEngine(SCENARIOS["proxies"], NOW);

describe("the fake engine's proxy settings refuse as the real one does", () => {
  it("refuses Manual without a host or a port, naming the one that is missing", async () => {
    const engine = start();

    await expect(engine.settingsPatch({ "proxy.mode": "manual" })).rejects.toMatchObject({ code: 1104, data: { kind: "invalid_input", field: "proxy.manual.host" } });
    await expect(engine.settingsPatch({ "proxy.mode": "manual", "proxy.manual.host": "proxy.example" })).rejects.toMatchObject({ data: { field: "proxy.manual.port" } });
    const view = await engine.settingsPatch({ "proxy.mode": "manual", "proxy.manual.host": "proxy.example", "proxy.manual.port": 3128 });

    expect(view["proxy.mode"]).toBe("manual");
  });

  it("refuses a port on the blocked-port list by its field, and one outside 1 to 65535 by what the setting allows", async () => {
    const engine = start();

    await expect(engine.settingsPatch({ "proxy.manual.port": 6000 })).rejects.toMatchObject({ data: { kind: "invalid_input", field: "proxy.manual.port" } });
    await expect(engine.settingsPatch({ "proxy.manual.port": 70_000 })).rejects.toMatchObject({ data: { kind: "invalid_input", path: "proxy.manual.port", allowed: { name: "wholeNumber", min: 1, max: 65_535 } } });
    await expect(engine.settingsPatch({ "proxy.manual.port": 3128 })).resolves.toBeDefined();
  });

  it("refuses a host that is not one with no field, and never quotes it", async () => {
    const engine = start();

    const refusal = await engine.settingsPatch({ "proxy.manual.host": "bad!host" }).catch((error: unknown) => error);

    expect(refusal).toMatchObject({ code: 1104, data: { kind: "invalid_input" } });
    expect((refusal as Error).message).not.toContain("bad!host");
    expect((refusal as { data: { field?: string } }).data.field).toBeUndefined();
  });

  it("refuses a bypass entry by its place and more than 256 entries", async () => {
    const engine = start();

    await expect(engine.settingsPatch({ "proxy.bypass": ["a.example", "https://b.example"] })).rejects.toThrow("proxy.bypass entry 2 is not a host, a *.domain, an address, or an address range");
    await expect(engine.settingsPatch({ "proxy.bypass": Array.from({ length: 257 }, (_, index) => `h${index}.example`) })).rejects.toThrow("proxy.bypass has more than 256 entries");
    const view = await engine.settingsPatch({ "proxy.bypass": ["a.example", "*.b.example", "10.0.0.0/8", "fd00::1"] });

    expect(view["proxy.bypass"]).toHaveLength(4);
  });
});
