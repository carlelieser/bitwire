import { describe, expect, it } from "vitest";

import type { EngineNotification } from "../engine/transport";
import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;

function start() {
  const engine = new FakeEngine(SCENARIOS.all, NOW);
  const events: EngineNotification[] = [];
  engine.bus.listen((notification) => events.push(notification));
  const find = async (name: string) => (await engine.jobList()).jobs.find((entry) => entry.name === name);
  return { engine, events, find };
}

describe("refusals", () => {
  it("fails a probe as the HTTP adapter does, with the status or detail in the data", async () => {
    const { engine } = start();
    const probe = (input: string) => engine.jobProbe({ input });

    await expect(probe("https://files.example.org/broken.zip")).rejects.toMatchObject({
      code: 1104,
      message: "files.example.org answered 404 Not Found",
      data: { kind: "invalid_input", error: { kind: "no_source", status: 404 } },
    });
    await expect(probe("https://unresolvable.example/a.zip")).rejects.toMatchObject({ data: { error: { kind: "network", detail: "unresolved_host" } } });
    await expect(probe("https://untrusted.example/a.zip")).rejects.toMatchObject({ data: { error: { kind: "tls", detail: "untrusted_certificate" } } });
    await expect(probe("https://withdrawn.example/a.zip")).rejects.toMatchObject({ data: { error: { kind: "tls", detail: "revoked_certificate" } } });
    await expect(probe("https://revocation-unknown.example/a.zip")).rejects.toMatchObject({ data: { error: { kind: "tls", detail: "revocation_unknown" } } });
  });

  it("refuses a name another download has, naming it in the data", async () => {
    const { engine, find } = start();
    const running = await find("ubuntu-26.04-desktop-amd64.iso");

    const renamed = engine.jobUpdate({ id: running?.id ?? "", name: "finishing-in-a-few-seconds.zip" });

    await expect(renamed).rejects.toMatchObject({ code: 1104, data: { kind: "invalid_input", takenName: "finishing-in-a-few-seconds.zip" } });
  });

  it("refuses a read-only folder as the disk would", async () => {
    const { engine, find } = start();
    const running = await find("ubuntu-26.04-desktop-amd64.iso");

    const moved = engine.jobUpdate({ id: running?.id ?? "", directory: "/Volumes/read-only" });

    await expect(moved).rejects.toMatchObject({ code: 1104, message: "folder /Volumes/read-only is not writable", data: { kind: "invalid_input", field: "directory", rule: { name: "notWritable" } } });
  });

  it("refuses renaming a download that sits in a read-only folder", async () => {
    const { engine, find } = start();
    const paused = await find("paused-all.bin");

    const renamed = engine.jobUpdate({ id: paused?.id ?? "", name: "renamed.bin" });

    await expect(renamed).rejects.toMatchObject({ code: 1301, data: { kind: "storage", storage: "permission_denied" } });
  });

  it("refuses a link no adapter downloads, and a missing download folder", async () => {
    const { engine } = start();

    await expect(engine.jobAdd({ inputs: ["https://a.example/unsupported.bin"] })).rejects.toMatchObject({ code: 1201, message: "no adapter downloads https://a.example/unsupported.bin" });
    await expect(engine.settingsPatch({ "storage.default_dir": "/Users/preview/missing" })).rejects.toMatchObject({
      message: "storage.default_dir is not an existing folder",
    });
  });

  it("refuses an add as an engine with a locked keychain does", async () => {
    const { engine } = start();

    await expect(engine.jobAdd({ inputs: ["https://a.example/keychain-locked.zip"] })).rejects.toMatchObject({
      code: 1301,
      data: { kind: "storage", error: { kind: "storage", detail: "credentials_unavailable" } },
    });
  });

  it("refuses an add as an engine that lost the key of saved cookies does", async () => {
    const { engine } = start();

    await expect(engine.jobAdd({ inputs: ["https://a.example/keychain-unreadable.zip"] })).rejects.toMatchObject({
      code: 1301,
      data: { kind: "storage", error: { kind: "storage", detail: "credentials_unreadable" } },
    });
  });
});

describe("settings", () => {
  it("refuses a value an environment variable fixes", async () => {
    await expect(start().engine.settingsPatch({ "connections.per_host": 2 })).rejects.toMatchObject({
      code: 1104,
      message: "connections.per_host is set by BITWIRE_CONNECTIONS_PER_HOST, which takes precedence",
    });
  });

  it("refuses a key the policy locks, naming the key and the layer, by patch and by name", async () => {
    const engine = new FakeEngine(SCENARIOS["policy-locked"], NOW);
    const data = { kind: "invalid_input", locked: { key: "connections.per_job", layer: "policy" } };

    await expect(engine.settingsPatch({ "connections.per_job": 2 })).rejects.toMatchObject({ code: 1104, data });
    await expect(engine.settingsReset({ keys: ["connections.per_job"] })).rejects.toMatchObject({ code: 1104, data });
  });

  it("leaves a key a variable fixes as it is when it is reset by name", async () => {
    const view = await start().engine.settingsReset({ keys: ["connections.per_host", "connections.per_job"] });

    expect(view["connections.per_host"]).toBe(4);
    expect(view["connections.per_job"]).toBe(12);
  });

  it("resets every other key and leaves the one the policy locks", async () => {
    const engine = new FakeEngine(SCENARIOS["policy-locked"], NOW);

    const view = await engine.settingsReset({});

    expect(view["connections.per_job"]).toBe(6);
    expect(view.sources["connections.per_job"]?.layer).toBe("policy");
  });

  it("stores a patch and tells listeners", async () => {
    const { engine, events } = start();

    const view = await engine.settingsPatch({ "connections.per_job": 3 });

    expect(view["connections.per_job"]).toBe(3);
    expect(view.sources["connections.per_job"]).toEqual({ layer: "stored" });
    expect(events.map((event) => event.method)).toEqual(["settings.changed"]);
  });

  it("leaves the welcome flow finished when every key is reset, and clears it when it is named", async () => {
    const { engine } = start();
    await engine.settingsPatch({ "welcome.version": 1 });

    const all = await engine.settingsReset({});

    expect(all["welcome.version"]).toBe(1);
    expect((await engine.settingsReset({ keys: ["welcome.version"] }))["welcome.version"]).toBe(0);
  });

  it("resets everything except what a variable or flag fixes", async () => {
    const view = await start().engine.settingsReset({});

    expect(view["connections.per_job"]).toBe(12);
    expect(view["retry.max_attempts"]).toBe(10);
    expect(view["connections.per_host"]).toBe(4);
    expect(view["connections.global"]).toBe(128);
  });

  it("refuses a clipboard extension that is not one by its place, never quoting it", async () => {
    const { engine } = start();

    await expect(engine.settingsPatch({ "clipboard.extensions": ["iso", "S3NT 1NEL"] })).rejects.toThrow("clipboard.extensions has entry 2, which is not a file extension");
  });

  it("keeps insecure hosts as the engine does and refuses one that is not a host", async () => {
    const { engine } = start();

    const view = await engine.settingsPatch({ "tls.insecure_hosts": ["NAS.local", "10.0.0.2", "nas.local"] });

    expect(view["tls.insecure_hosts"]).toEqual(["10.0.0.2", "nas.local"]);
    await expect(engine.settingsPatch({ "tls.insecure_hosts": ["bad!host"] })).rejects.toMatchObject({ code: 1104, message: "tls.insecure_hosts entry 1 is not a host name or IP address", data: { kind: "invalid_input" } });
    await expect(engine.settingsPatch({ "tls.insecure_hosts": ["nas.local", "999.1.1.1"] })).rejects.toThrow("tls.insecure_hosts entry 2 is not a host name or IP address");
    await expect(new FakeEngine(SCENARIOS["insecure-hosts-variable"], NOW).settingsPatch({ "tls.insecure_hosts": [] })).rejects.toMatchObject({ message: "tls.insecure_hosts is set by BITWIRE_TLS_INSECURE_HOSTS, which takes precedence", data: { kind: "invalid_input" } });
  });

  it("leaves a key out once a patch unsets it with null, as the engine does", async () => {
    const { engine } = start();
    await engine.settingsPatch({ "proxy.manual.host": "proxy.example" });

    const view = await engine.settingsPatch({ "proxy.manual.host": null });

    expect(view["proxy.manual.host"]).toBeUndefined();
  });
});
