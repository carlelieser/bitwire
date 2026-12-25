import { screen } from "@solidjs/testing-library";
import { restore } from "../actions";
import { describe, expect, it } from "vitest";

import { APPLY_LINE, UPDATES_LINE, POLICY_NOTE, describedText, field, flush, has, open, radio, typeSelect } from "../../testing/proxySection";

describe("a value the managed policy fixes", () => {
  it("disables every control and says the policy sets each, and the engine is never asked", async () => {
    const { user, patches } = await open("proxies-policy");

    expect(screen.getAllByRole("radio").map((choice) => (choice as HTMLInputElement).disabled)).toEqual([true, true, true]);
    for (const name of ["Host", "Port", "Bypass"]) {
      expect(field(name).disabled).toBe(true);
    }
    expect(typeSelect().disabled).toBe(true);
    expect(
      (
        screen.getByRole("switch", {
          name: "Resolve DNS through proxy",
        }) as HTMLInputElement
      ).disabled,
    ).toBe(true);
    expect(screen.getAllByText(POLICY_NOTE)).toHaveLength(5);
    expect(describedText(field("Bypass"))).toEqual([`Downloads from these go directly, not through the proxy. ${POLICY_NOTE}`]);

    await user.click(radio("None"));
    await flush();

    expect(patches).toEqual([]);
    expect(radio("Manual").checked).toBe(true);
  });

  it("points each field at the line that says why", async () => {
    await open("proxies-policy");

    expect(describedText(field("Host"))).toEqual([POLICY_NOTE]);
    expect(describedText(screen.getByRole("radiogroup", { name: "Mode" }))).toEqual([APPLY_LINE, UPDATES_LINE, POLICY_NOTE]);
  });

  it("says which variable sets the mode, with the other rows hidden", async () => {
    await open("proxies-variable");

    expect(radio("None").checked).toBe(true);
    expect(screen.getByText("Set by the BITWIRE_PROXY_MODE variable.")).toBeTruthy();
    expect(has("Bypass")).toBe(false);
  });
});

describe("a change made elsewhere", () => {
  it("shows the rows of the mode another window sets, and what it saved", async () => {
    const { engine } = await open();

    await engine.settingsPatch({
      "proxy.manual.host": "proxy.lan",
      "proxy.manual.port": 3128,
      "proxy.mode": "manual",
    });
    await flush();

    expect(radio("Manual").checked).toBe(true);
    expect([field("Host").value, field("Port").value]).toEqual(["proxy.lan", "3128"]);
  });

  it("forgets the Manual choice that waited for a host once the mode is Manual, so a later change shows what it set", async () => {
    const { user, engine } = await open();
    await user.click(radio("Manual"));

    await engine.settingsPatch({
      "proxy.manual.host": "proxy.lan",
      "proxy.manual.port": 3128,
      "proxy.mode": "manual",
    });
    await flush();
    await engine.settingsPatch({ "proxy.mode": "none" });
    await flush();

    expect(radio("None").checked).toBe(true);
    expect(has("Host")).toBe(false);
  });
});

describe("a field the person is typing in", () => {
  it("keeps the typed text when another window changes a setting", async () => {
    const { user, engine } = await open("proxies-manual");
    await user.clear(field("Host"));
    await user.type(field("Host"), "typed.exam");

    await engine.settingsPatch({ "proxy.bypass": ["other.example.com"] });
    await flush();

    expect(field("Host").value).toBe("typed.exam");
    expect(field("Bypass").value).toBe("other.example.com");
  });

  it("keeps the typed text across a reconnect, and shows what the engine holds in the other fields", async () => {
    const { user, engine, reconnect } = await open("proxies-manual");
    await user.clear(field("Port"));
    await user.type(field("Port"), "31");

    await engine.settingsPatch({ "proxy.manual.type": "http" });
    await reconnect();

    expect(field("Port").value).toBe("31");
    expect(has("Resolve DNS through proxy")).toBe(false);
  });
});

describe("Restore defaults of the section", () => {
  it("returns the mode, the proxy, Resolve DNS, and the bypass list to their defaults, and the rows follow", async () => {
    const { stores, engine } = await open("proxies-manual");

    expect(await restore(stores, "proxies")).toBeUndefined();
    await flush();

    const view = await engine.settingsGet();
    expect([view["proxy.mode"], view["proxy.manual.type"], view["proxy.manual.host"], view["proxy.manual.port"], view["proxy.remote_dns"], view["proxy.bypass"]]).toEqual([
      "system",
      "http",
      undefined,
      undefined,
      true,
      [],
    ]);
    expect(radio("System").checked).toBe(true);
    expect(has("Host")).toBe(false);
  });
});
