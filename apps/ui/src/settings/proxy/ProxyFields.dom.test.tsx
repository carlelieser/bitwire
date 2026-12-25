import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { HOST_PROBLEM, PORT_PROBLEM, describedText, field, flush, has, holdPatches, isolated, open, radio, type, typeSelect } from "../../testing/proxySection";

describe("the manual proxy's fields", () => {
  it("shows what is saved, and Resolve DNS only for SOCKS5", async () => {
    const { user, patches } = await open("proxies-manual");

    expect([field("Host").value, field("Port").value]).toEqual(["proxy.example.com", "1080"]);
    expect(typeSelect().textContent).toContain("SOCKS5");
    expect(
      (
        screen.getByRole("switch", {
          name: "Resolve DNS through proxy",
        }) as HTMLInputElement
      ).checked,
    ).toBe(true);

    await user.click(typeSelect());
    await user.click(screen.getByRole("option", { name: "HTTP" }));
    await flush();

    expect(patches).toEqual([{ "proxy.manual.type": "http" }]);
    expect(has("Resolve DNS through proxy")).toBe(false);
  });

  it("sends Resolve DNS through proxy as the switch is set", async () => {
    const { user, patches } = await open("proxies-manual");

    await user.click(screen.getByRole("switch", { name: "Resolve DNS through proxy" }));
    await flush();

    expect(patches).toEqual([{ "proxy.remote_dns": false }]);
  });

  it("offers HTTP, HTTPS, and SOCKS5", async () => {
    const { user } = await open("proxies-manual");

    await user.click(typeSelect());

    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual(["HTTP", "HTTPS", "SOCKS5"]);
  });

  it("refuses a host that is not one under Host, keeps what was typed visible, and sends nothing", async () => {
    const { user, patches } = await open("proxies-manual");

    await type(user, "Host", "https://proxy.example.com");

    expect(patches).toEqual([]);
    expect(field("Host").value).toBe("https://proxy.example.com");
    expect(field("Host").getAttribute("aria-invalid")).toBe("true");
    expect(describedText(field("Host"))).toEqual([HOST_PROBLEM]);
    expect(screen.getByRole("alert").textContent).toBe(HOST_PROBLEM);
  });

  it("refuses a blank host and an out-of-range port with the ruled sentences", async () => {
    const { user, patches } = await open("proxies-manual");

    await type(user, "Host", "");
    expect(describedText(field("Host"))).toEqual([HOST_PROBLEM]);
    await type(user, "Port", "70000");

    expect(describedText(field("Port"))).toEqual([PORT_PROBLEM]);
    expect(patches).toEqual([]);
  });

  it("applies a field when it is left, as when Enter is pressed", async () => {
    const { user, patches } = await open("proxies-manual");

    await user.clear(field("Port"));
    await user.type(field("Port"), "3128");
    await user.tab();
    await flush();

    expect(patches).toEqual([{ "proxy.manual.port": 3128 }]);
  });

  it("says a blocked port can't be used, keeps the port in force, and the sentence goes when the person types again", async () => {
    const { user, patches } = await open("proxies-manual");

    await type(user, "Port", "6000");

    expect(patches).toEqual([{ "proxy.manual.port": 6000 }]);
    expect(describedText(field("Port"))).toEqual(["That port can't be used for a proxy. Enter another port."]);
    expect(field("Port").value).toBe("1080");

    await user.type(field("Port"), "1");

    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("drops a refusal that comes after the person typed in the field again", async () => {
    const { user, engine } = await open("proxies-manual");
    const held = holdPatches(engine);

    await type(user, "Port", "6000");
    await user.clear(field("Port"));
    await user.type(field("Port"), "70");
    await held.release(0);

    expect(held.sent).toEqual([{ "proxy.manual.port": 6000 }]);
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("never shows the engine's own words for a refusal", async () => {
    const { user } = await open("proxies-manual");

    await type(user, "Port", "25");

    expect(document.body.textContent).not.toContain("proxy.manual.port");
    expect(document.body.textContent).not.toContain("blocked-port list");
  });
});

describe("the bypass list", () => {
  it("shows the list one entry to a line, with the ruled help", async () => {
    await open("proxies-manual");

    expect(field("Bypass").value).toBe("files.example.com\n*.lan\n10.0.0.0/8");
    expect(describedText(field("Bypass"))).toEqual(["Downloads from these go directly, not through the proxy."]);
  });

  it("names the first bad line by its place, sends nothing, and keeps the list in force", async () => {
    const { user, patches, engine } = await open("proxies-manual");

    await user.clear(field("Bypass"));
    await user.type(field("Bypass"), "ok.example{Enter}https://bad.example");
    await user.tab();
    await flush();

    expect(patches).toEqual([]);
    expect(describedText(field("Bypass"))).toEqual([`Line ${isolated(2)} isn't a host, a *.domain, an address, or an address range.`]);
    expect(field("Bypass").getAttribute("aria-invalid")).toBe("true");
    expect((await engine.settingsGet())["proxy.bypass"]).toEqual(["files.example.com", "*.lan", "10.0.0.0/8"]);
  });

  it("saves the whole list when the field is left, Enter adding a line rather than saving", async () => {
    const { user, patches } = await open("proxies-manual");

    await user.click(field("Bypass"));
    await user.keyboard("{Control>}{End}{/Control}{Enter}nas.local");
    expect(patches).toEqual([]);
    await user.tab();
    await flush();

    expect(patches).toEqual([
      {
        "proxy.bypass": ["files.example.com", "*.lan", "10.0.0.0/8", "nas.local"],
      },
    ]);
  });

  it("sends nothing when leaving the field changes no entry", async () => {
    const { user, patches } = await open("proxies-manual");

    await user.click(field("Bypass"));
    await user.keyboard("{Control>}{End}{/Control}{Enter}{Enter}");
    await user.tab();
    await flush();

    expect(patches).toEqual([]);
  });

  it("is shown with System chosen and hidden with None", async () => {
    const { user } = await open();
    expect(has("Bypass")).toBe(true);

    await user.click(radio("None"));
    await flush();

    expect(has("Bypass")).toBe(false);
  });
});
