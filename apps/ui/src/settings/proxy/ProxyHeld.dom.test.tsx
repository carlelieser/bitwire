import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { restore } from "../actions";
import { PENDING_LINE, PORT_BLOCKED, field, flush, has, open, radio, type } from "../../testing/proxySection";

describe("a fixed host with the port unset", () => {
  it("saves a typed port alone, never naming the host the variable fixes", async () => {
    const { user, patches, engine } = await open("proxies-variable-host");

    expect(field("Host").disabled).toBe(true);
    await type(user, "Port", "3128");

    expect(patches).toEqual([{ "proxy.manual.port": 3128 }]);
    expect((await engine.settingsGet())["proxy.manual.port"]).toBe(3128);
    expect(screen.queryByText(PENDING_LINE)).toBeNull();
  });
});

describe("a pair the engine refuses", () => {
  it("keeps the host and the port, shows the refusal under Port, and sends both again on a retry", async () => {
    const { user, patches } = await open();
    await user.click(radio("Manual"));
    await type(user, "Host", "proxy.example.com");

    await type(user, "Port", "6000");

    expect(patches).toEqual([{ "proxy.manual.host": "proxy.example.com", "proxy.manual.port": 6000, "proxy.mode": "manual" }]);
    expect(field("Host").value).toBe("proxy.example.com");
    expect(field("Port").value).toBe("6000");
    expect(screen.getByRole("alert").textContent).toBe(PORT_BLOCKED);

    await type(user, "Port", "3128");

    expect(patches.at(-1)).toEqual({ "proxy.manual.host": "proxy.example.com", "proxy.manual.port": 3128, "proxy.mode": "manual" });
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("keeps a valid host held when the port typed is not valid, and sends nothing", async () => {
    const { user, patches } = await open();
    await user.click(radio("Manual"));
    await type(user, "Host", "proxy.example.com");

    await type(user, "Port", "99999");

    expect(patches).toEqual([]);
    expect(field("Host").value).toBe("proxy.example.com");
    expect(screen.getByText(PENDING_LINE)).toBeTruthy();
  });
});

describe("Type and Resolve DNS while the proxy has no host and port", () => {
  it("wait for the pair, show what was chosen, and show no setting key", async () => {
    const { user, patches, engine } = await open("proxies-variable-manual");

    await user.click(screen.getByRole("button", { name: /^Type/ }));
    await user.click(screen.getByRole("option", { name: "SOCKS5" }));
    await flush();

    expect(patches).toEqual([]);
    expect(screen.getByRole("button", { name: /^Type/ }).textContent).toContain("SOCKS5");
    expect(has("Resolve DNS through proxy")).toBe(true);
    expect(document.body.textContent).not.toMatch(/proxy\.(mode|manual)/);

    await type(user, "Host", "proxy.example.com");
    await type(user, "Port", "1080");

    expect(patches).toEqual([{ "proxy.manual.host": "proxy.example.com", "proxy.manual.port": 1080, "proxy.manual.type": "socks5" }]);
    expect((await engine.settingsGet())["proxy.manual.type"]).toBe("socks5");
  });
});

describe("what is held", () => {
  it("is still in its field, with the pending line, when the person leaves the section and comes back, and nothing was sent", async () => {
    const { user, patches, remount } = await open();
    await user.click(radio("Manual"));
    await type(user, "Host", "proxy.example.com");

    await remount();

    expect(radio("Manual").checked).toBe(true);
    expect(field("Host").value).toBe("proxy.example.com");
    expect(screen.getByText(PENDING_LINE)).toBeTruthy();
    expect(patches).toEqual([]);
  });

  it("stays across a reconnect", async () => {
    const { user, reconnect } = await open();
    await user.click(radio("Manual"));
    await type(user, "Host", "proxy.example.com");

    await reconnect();

    expect(field("Host").value).toBe("proxy.example.com");
    expect(screen.getByText(PENDING_LINE)).toBeTruthy();
  });

  it("is cleared by Restore defaults", async () => {
    const { user, stores, remount } = await open();
    await user.click(radio("Manual"));
    await type(user, "Host", "proxy.example.com");

    expect(await restore(stores, "proxies")).toBeUndefined();
    await flush();
    await remount();

    expect(radio("System").checked).toBe(true);
    expect(has("Host")).toBe(false);
    await user.click(radio("Manual"));
    expect(field("Host").value).toBe("");
  });

  it("gives way to a host another client saves, which then shows", async () => {
    const { user, engine, patches } = await open();
    await user.click(radio("Manual"));
    await type(user, "Host", "held.example.com");

    await engine.settingsPatch({ "proxy.manual.host": "other.example.com" });
    await flush();

    expect(field("Host").value).toBe("other.example.com");
    expect(patches).toEqual([{ "proxy.manual.host": "other.example.com" }]);
  });

  it("gives up waiting for Manual when another client saves a host and a port, and shows the mode in force", async () => {
    const { user, engine } = await open();
    await user.click(radio("Manual"));

    await engine.settingsPatch({ "proxy.manual.host": "other.example.com", "proxy.manual.port": 3128 });
    await flush();

    expect(radio("System").checked).toBe(true);
    expect(screen.queryByText(PENDING_LINE)).toBeNull();
  });
});
