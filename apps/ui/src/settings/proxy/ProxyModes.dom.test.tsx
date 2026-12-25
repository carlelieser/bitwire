import { screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { APPLY_LINE, PENDING_LINE, PORT_PROBLEM, SYSTEM_LINE, UPDATES_LINE, describedText, field, flush, has, holdPatches, open, radio, type } from "../../testing/proxySection";
import { refused } from "../../preview/refusals";

describe("Settings → Proxies, by mode", () => {
  it("shows Mode with System chosen, its three lines, and Bypass; Type, Host, Port, and Resolve DNS stay out", async () => {
    await open();

    expect(radio("System").checked).toBe(true);
    expect(screen.getAllByRole("radio").map((choice) => choice.getAttribute("value"))).toEqual(["system", "manual", "none"]);
    for (const line of [SYSTEM_LINE, APPLY_LINE, UPDATES_LINE]) {
      expect(screen.getByText(line)).toBeTruthy();
    }
    expect(has("Bypass")).toBe(true);
    for (const hidden of ["Type", "Host", "Port", "Resolve DNS through proxy"]) {
      expect(has(hidden)).toBe(false);
    }
    expect(screen.queryByText(PENDING_LINE)).toBeNull();
  });

  it("hides every row but Mode with None chosen, and the System line goes", async () => {
    const { user, patches } = await open();

    await user.click(radio("None"));
    await flush();

    expect(patches).toEqual([{ "proxy.mode": "none" }]);
    expect(radio("None").checked).toBe(true);
    expect(has("Bypass")).toBe(false);
    expect(screen.queryByText(SYSTEM_LINE)).toBeNull();
    expect(screen.getByText(APPLY_LINE)).toBeTruthy();
    expect(screen.getByText(UPDATES_LINE)).toBeTruthy();
  });

  it("describes the choices by every line under Mode", async () => {
    await open();

    expect(describedText(screen.getByRole("radiogroup", { name: "Mode" }))).toEqual([SYSTEM_LINE, APPLY_LINE, UPDATES_LINE]);
  });

  it("is reached and changed by keyboard", async () => {
    const { user, patches } = await open();

    radio("System").focus();
    await user.keyboard("{ArrowRight}");
    await flush();

    expect(radio("Manual").checked).toBe(true);
    expect(patches).toEqual([]);
  });
});

describe("choosing Manual before a host and a port are set", () => {
  it("keeps the earlier mode in force, shows Type, Host, Port, and the line that says what is missing, and sends nothing", async () => {
    const { user, patches, engine } = await open();

    await user.click(radio("Manual"));
    await flush();

    expect(radio("Manual").checked).toBe(true);
    expect(patches).toEqual([]);
    expect((await engine.settingsGet())["proxy.mode"]).toBe("system");
    expect(screen.getByText(PENDING_LINE)).toBeTruthy();
    expect(screen.queryByText(SYSTEM_LINE)).toBeNull();
    for (const shown of ["Type", "Host", "Port", "Bypass"]) {
      expect(has(shown)).toBe(true);
    }
    expect(has("Resolve DNS through proxy")).toBe(false);
  });

  it("keeps a valid host until the port is valid too, then saves both with the mode in one change, so the engine never sees Manual without both", async () => {
    const { user, patches, engine } = await open();
    await user.click(radio("Manual"));

    await type(user, "Host", "proxy.example.com");
    expect(patches).toEqual([]);
    expect(field("Host").value).toBe("proxy.example.com");
    expect(screen.getByText(PENDING_LINE)).toBeTruthy();

    await type(user, "Port", "3128");

    expect(patches).toEqual([
      {
        "proxy.manual.host": "proxy.example.com",
        "proxy.manual.port": 3128,
        "proxy.mode": "manual",
      },
    ]);
    const view = await engine.settingsGet();
    expect([view["proxy.mode"], view["proxy.manual.host"], view["proxy.manual.port"]]).toEqual(["manual", "proxy.example.com", 3128]);
    expect(screen.queryByText(PENDING_LINE)).toBeNull();
    expect(radio("Manual").checked).toBe(true);
  });

  it("takes the port first and the host second just the same", async () => {
    const { user, patches } = await open();
    await user.click(radio("Manual"));

    await type(user, "Port", "8080");
    await type(user, "Host", "10.0.0.5");

    expect(patches).toEqual([
      {
        "proxy.manual.host": "10.0.0.5",
        "proxy.manual.port": 8080,
        "proxy.mode": "manual",
      },
    ]);
  });

  it("saves both and the mode once, whichever answer is still out, when the host and the port are committed back to back", async () => {
    const { user, engine } = await open();
    const held = holdPatches(engine);
    await user.click(radio("Manual"));

    await type(user, "Host", "proxy.example.com");
    await type(user, "Port", "3128");
    await held.release(0);

    expect(held.sent).toEqual([
      {
        "proxy.manual.host": "proxy.example.com",
        "proxy.manual.port": 3128,
        "proxy.mode": "manual",
      },
    ]);
    const view = await engine.settingsGet();
    expect(view["proxy.mode"]).toBe("manual");
    expect(screen.queryByText(PENDING_LINE)).toBeNull();
  });

  it("leaves the choice when another is made, and sends no mode for the one still in force", async () => {
    const { user, patches } = await open();
    await user.click(radio("Manual"));

    await user.click(radio("System"));
    await flush();

    expect(patches).toEqual([]);
    expect(has("Host")).toBe(false);
    expect(screen.getByText(SYSTEM_LINE)).toBeTruthy();
  });

  it("goes straight to Manual when a host and a port are saved", async () => {
    const { user, patches } = await open("proxies-manual");
    await user.click(radio("None"));
    await flush();

    await user.click(radio("Manual"));
    await flush();

    expect(patches).toEqual([{ "proxy.mode": "none" }, { "proxy.mode": "manual" }]);
    expect(field("Host").value).toBe("proxy.example.com");
    expect(screen.queryByText(PENDING_LINE)).toBeNull();
  });

  it("shows a refusal of Manual under Mode when the row it names is not shown", async () => {
    const { user, engine } = await open("proxies-manual");
    await user.click(radio("None"));
    await flush();
    vi.spyOn(engine, "settingsPatch").mockRejectedValue(refused({ kind: "invalid_input", field: "proxy.manual.port" }, "proxy.mode is manual without proxy.manual.port"));

    await user.click(radio("Manual"));
    await flush();

    expect(radio("None").checked).toBe(true);
    expect(has("Port")).toBe(false);
    expect(describedText(screen.getByRole("radiogroup", { name: "Mode" }))).toContain(PORT_PROBLEM);
    expect(screen.getByRole("alert").textContent).toBe(PORT_PROBLEM);
  });
});

describe("a mode fixed as Manual with no host or port", () => {
  it("saves a typed host and port together, which the engine accepts only as a pair, and never sends the fixed mode", async () => {
    const { user, patches, engine } = await open("proxies-variable-manual");

    expect(radio("Manual").checked).toBe(true);
    expect(radio("Manual").disabled).toBe(true);
    await type(user, "Host", "proxy.example.com");
    expect(patches).toEqual([]);
    expect(screen.queryByRole("alert")).toBeNull();
    await type(user, "Port", "3128");

    expect(patches).toEqual([{ "proxy.manual.host": "proxy.example.com", "proxy.manual.port": 3128 }]);
    const view = await engine.settingsGet();
    expect([view["proxy.manual.host"], view["proxy.manual.port"]]).toEqual(["proxy.example.com", 3128]);
    expect(screen.queryByText(PENDING_LINE)).toBeNull();
  });
});
