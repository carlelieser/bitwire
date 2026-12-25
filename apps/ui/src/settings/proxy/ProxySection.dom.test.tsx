import { render, screen } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { EngineApi, type SettingsPatchParams } from "../../engine/rpc.gen";
import type { EngineConnection } from "../../engine/session";
import { FakeEngine } from "../../preview/engine";
import { SCENARIOS, type ScenarioName } from "../../preview/scenario";
import { FakeTransport } from "../../preview/transport";
import type { Shell } from "../../shell";
import { person } from "../../testing/user";
import { createClientSettings } from "../client";
import { restore } from "../actions";
import { createEngineSettings } from "../engine";
import { SectionContent } from "../SectionContent";
import { proxiesSection } from "./section";

const NOW = 1_800_000_000;
const flush = () => vi.advanceTimersByTimeAsync(0);

const SYSTEM_LINE = "Bitwire doesn't use this computer's proxy settings yet, so downloads connect directly.";
const APPLY_LINE = "Changes apply to new connections at once, including those of downloads already running.";
const UPDATES_LINE = "Update checks use this computer's proxy settings, not these, for now.";
const PENDING_LINE = "Enter the proxy's host and port to use it.";
const HOST_PROBLEM = "Enter a host name or address, such as proxy.example.com.";
const PORT_PROBLEM = "Enter a port from 1 to 65535.";
const isolated = (text: string | number) => `\u2068${text}\u2069`;
const POLICY_NOTE = "Set by your organization's policy.";

async function open(scenario: ScenarioName = "proxies") {
  const engine = new FakeEngine(SCENARIOS[scenario], NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const api = new EngineApi(transport);
  const settings = createRoot(() => createEngineSettings(api, transport, () => true));
  const client = createRoot(() => createClientSettings({ storage: localStorage, announce: () => undefined }));
  const connection = { isConnected: () => true } as unknown as EngineConnection;
  await flush();
  render(() => <SectionContent api={api} engine={settings} client={client} shell={{} as Shell} connection={connection} dataDir={undefined} section={proxiesSection()} />);
  await flush();
  const patches: SettingsPatchParams[] = [];
  const patch = engine.settingsPatch.bind(engine);
  vi.spyOn(engine, "settingsPatch").mockImplementation((params = {}) => (patches.push(params), patch(params)));
  return { user: person(), engine, patches, stores: { engine: settings, client } };
}

const typeSelect = () => screen.getByRole("button", { name: /^Type/ }) as HTMLButtonElement;
const radio = (name: string) => screen.getByRole("radio", { name }) as HTMLInputElement;
const field = (name: string) => screen.getByLabelText(name) as HTMLInputElement;
const has = (name: string) => screen.queryByLabelText(name) !== null;
const describedText = (element: HTMLElement) => (element.getAttribute("aria-describedby") ?? "").split(" ").filter((id) => id !== "").map((id) => document.getElementById(id)?.textContent);

async function type(user: ReturnType<typeof person>, name: string, text: string) {
  await user.clear(field(name));
  if (text !== "") {
    await user.type(field(name), text);
  }
  await user.keyboard("{Enter}");
  await flush();
}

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

  it("saves the host alone while the port is missing, then the port with the mode, so the engine never sees Manual without both", async () => {
    const { user, patches, engine } = await open();
    await user.click(radio("Manual"));

    await type(user, "Host", "proxy.example.com");
    expect(patches).toEqual([{ "proxy.manual.host": "proxy.example.com" }]);
    expect(screen.getByText(PENDING_LINE)).toBeTruthy();

    await type(user, "Port", "3128");

    expect(patches.at(-1)).toEqual({ "proxy.manual.port": 3128, "proxy.mode": "manual" });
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

    expect(patches).toEqual([{ "proxy.manual.port": 8080 }, { "proxy.manual.host": "10.0.0.5", "proxy.mode": "manual" }]);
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
});

describe("the manual proxy's fields", () => {
  it("shows what is saved, and Resolve DNS only for SOCKS5", async () => {
    const { user, patches } = await open("proxies-manual");

    expect([field("Host").value, field("Port").value]).toEqual(["proxy.example.com", "1080"]);
    expect(typeSelect().textContent).toContain("SOCKS5");
    expect((screen.getByRole("switch", { name: "Resolve DNS through proxy" }) as HTMLInputElement).checked).toBe(true);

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

    expect(patches).toEqual([{ "proxy.bypass": ["files.example.com", "*.lan", "10.0.0.0/8", "nas.local"] }]);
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

describe("a value the managed policy fixes", () => {
  it("disables every control and says the policy sets each, and the engine is never asked", async () => {
    const { user, patches } = await open("proxies-policy");

    expect(screen.getAllByRole("radio").map((choice) => (choice as HTMLInputElement).disabled)).toEqual([true, true, true]);
    for (const name of ["Host", "Port", "Bypass"]) {
      expect(field(name).disabled).toBe(true);
    }
    expect(typeSelect().disabled).toBe(true);
    expect((screen.getByRole("switch", { name: "Resolve DNS through proxy" }) as HTMLInputElement).disabled).toBe(true);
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

    await engine.settingsPatch({ "proxy.manual.host": "proxy.lan", "proxy.manual.port": 3128, "proxy.mode": "manual" });
    await flush();

    expect(radio("Manual").checked).toBe(true);
    expect([field("Host").value, field("Port").value]).toEqual(["proxy.lan", "3128"]);
  });

  it("forgets the Manual choice that waited for a host once the mode is Manual, so a later change shows what it set", async () => {
    const { user, engine } = await open();
    await user.click(radio("Manual"));

    await engine.settingsPatch({ "proxy.manual.host": "proxy.lan", "proxy.manual.port": 3128, "proxy.mode": "manual" });
    await flush();
    await engine.settingsPatch({ "proxy.mode": "none" });
    await flush();

    expect(radio("None").checked).toBe(true);
    expect(has("Host")).toBe(false);
  });
});

describe("Restore defaults of the section", () => {
  it("returns the mode, the proxy, Resolve DNS, and the bypass list to their defaults, and the rows follow", async () => {
    const { stores, engine } = await open("proxies-manual");

    expect(await restore(stores, "proxies")).toBeUndefined();
    await flush();

    const view = await engine.settingsGet();
    expect([view["proxy.mode"], view["proxy.manual.type"], view["proxy.manual.host"], view["proxy.manual.port"], view["proxy.remote_dns"], view["proxy.bypass"]]).toEqual(["system", "http", undefined, undefined, true, []]);
    expect(radio("System").checked).toBe(true);
    expect(has("Host")).toBe(false);
  });
});
