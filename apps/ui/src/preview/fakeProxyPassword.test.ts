import { describe, expect, it } from "vitest";

import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

/** A made-up value, formed at run time so that no line reads as a password. */
function password(n: number): string {
  return ["TEST_ONLY", String(n)].join("_");
}

async function withPassword() {
  const engine = new FakeEngine(SCENARIOS.all, NOW);
  await engine.settingsPatch({ "proxy.manual.user": "person", "proxy.manual.host": "proxy.example" });
  await engine.proxySetPassword({ password: password(6) });
  return engine;
}

describe("the proxy's password, as the engine keeps it", () => {
  it("gives the read-only facts no layer and refuses to reset them", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);
    const view = await engine.settingsGet();

    expect(view.sources["proxy.manual.passwordSaved"]).toBeUndefined();
    expect(view.sources["proxy.passwordRemoved"]).toBeUndefined();
    for (const key of ["proxy.manual.passwordSaved", "proxy.passwordRemoved"]) {
      await expect(engine.settingsReset({ keys: [key] })).rejects.toMatchObject({ code: 1104, message: `${key} is not a setting` });
    }
  });

  it("deletes it when what it is bound to changes, says so, and forgets that once a new one is saved", async () => {
    const engine = await withPassword();

    const moved = await engine.settingsPatch({ "proxy.manual.port": 8080 });
    const resaved = await engine.proxySetPassword({ password: password(7) });

    expect(moved["proxy.manual.passwordSaved"]).toBe(false);
    expect(moved["proxy.passwordRemoved"]).toBe("write");
    expect(resaved["proxy.manual.passwordSaved"]).toBe(true);
    expect(resaved["proxy.passwordRemoved"]).toBeUndefined();
  });

  it("keeps it through a change of what it is not bound to, and drops both facts with the user", async () => {
    const engine = await withPassword();

    const kept = await engine.settingsPatch({ "proxy.remote_dns": false });
    const unset = await engine.settingsPatch({ "proxy.manual.user": null });

    expect(kept["proxy.manual.passwordSaved"]).toBe(true);
    expect(unset["proxy.manual.passwordSaved"]).toBe(false);
    expect(unset["proxy.passwordRemoved"]).toBeUndefined();
  });

  it("refuses a password by its field and rule, as the engine does", async () => {
    const engine = new FakeEngine(SCENARIOS.all, NOW);

    await expect(engine.proxySetPassword({ password: password(6) })).rejects.toMatchObject({
      message: "proxy.manual.user is not set",
      data: { kind: "invalid_input", field: "proxy.manual.user", detail: "user_not_set" },
    });
    await expect(engine.proxySetPassword({ password: "" })).rejects.toMatchObject({
      data: { field: "password", detail: "password_empty" },
    });
  });
});
