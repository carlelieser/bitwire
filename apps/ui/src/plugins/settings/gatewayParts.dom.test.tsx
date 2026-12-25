// The real gateway over an engine that lists some methods: a part whose
// methods are missing is not drawn, and nothing is drawn disabled (A-103).

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { EngineError } from "../../engine/errors";
import { person, settle, settleReads } from "../../testing/user";
import { wholeText } from "../../testing/wholeText";
import { PluginsProvider } from "../context";
import { engineGateway } from "../engineGateway";
import { PluginsSection } from "./PluginsSection";

/** Every `plugin.*` method the Plugins section can call, written out apart from the preview's list. */
const SERVED = [
  "plugin.disable",
  "plugin.enable",
  "plugin.getSettings",
  "plugin.grant",
  "plugin.inspect",
  "plugin.install",
  "plugin.invoke",
  "plugin.list",
  "plugin.logs",
  "plugin.options",
  "plugin.revoke",
  "plugin.run",
  "plugin.setSettings",
  "plugin.ui",
  "plugin.uninstall",
  "plugin.update",
];

const without = (...names: string[]) => SERVED.filter((method) => !names.includes(method));

const NTFY = {
  id: "ntfy",
  name: "ntfy",
  version: "1.0.0",
  description: "",
  status: "enabled",
  isSideloaded: false,
  hasUi: true,
  update: { version: "2.0.0", addsCapabilities: false },
  capabilities: [{ name: "network", scope: { hosts: ["ntfy.sh"] }, risk: "medium", isOptional: false, state: "granted" }],
};

const LOGS = { entries: [], calls: 1, faults: 0, peakMemoryBytes: 1, droppedEvents: 0, tasks: [{ name: "check" }] };

const ANSWERS: Record<string, unknown> = {
  "plugin.list": { plugins: [NTFY], canSideload: true },
  "plugin.ui": { id: "ntfy", document: { version: 1 } },
  "plugin.getSettings": { values: {} },
  "plugin.logs": LOGS,
};

async function showList(methods: readonly string[], answer: (method: string) => Promise<unknown> = async (method) => ANSWERS[method] ?? {}) {
  const calls: string[] = [];
  const link = { call: (method: string) => (calls.push(method), answer(method)), listen: () => () => undefined };
  render(() => (
    <PluginsProvider gateway={engineGateway(link, methods)}>
      <PluginsSection choosePackage={async () => null} />
    </PluginsProvider>
  ));
  await settleReads();
  return calls;
}

async function showPage(methods: readonly string[], answer?: (method: string) => Promise<unknown>) {
  const calls = await showList(methods, answer);
  await person().click(screen.getByRole("button", { name: "ntfy" }));
  settle();
  return calls;
}

async function openTab(name: string) {
  await person().click(screen.getByRole("tab", { name }));
  await settleReads();
}

const tabs = () => screen.getAllByRole("tab").map((tab) => tab.textContent);
const buttons = (pattern: RegExp) => screen.queryAllByRole("button", { name: pattern });

describe("a plugin's page against an engine", () => {
  it("shows no Settings tab, while the list and its switch work, without plugin.ui", async () => {
    await showPage(without("plugin.ui"));

    expect(tabs()).toEqual(["Permissions", "Activity", "About"]);
    expect(screen.getByRole("switch", { name: "Turn on ntfy" })).toBeTruthy();
  });

  it("shows the Settings tab when the engine lists the plugin methods it needs", async () => {
    await showPage(SERVED);

    expect(tabs()).toEqual(["Settings", "Permissions", "Activity", "About"]);
  });

  it.each(["plugin.getSettings", "plugin.setSettings", "plugin.options", "plugin.invoke"])("shows no Settings tab without %s, which its form needs", async (missing) => {
    await showPage(without(missing));

    expect(tabs()).not.toContain("Settings");
  });

  it("asks for no description without plugin.invoke, which a plugin's actions need", async () => {
    const calls = await showList(without("plugin.invoke"));

    expect(calls).toEqual(["plugin.list"]);
  });

  it("hides the Activity tab once plugin.logs meets method_not_found, with no error shown", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const missing = new EngineError({ code: -32601, message: "unknown method plugin.logs", data: { kind: "method_not_found" } });
    await showPage(SERVED, (method) => (method === "plugin.logs" ? Promise.reject(missing) : Promise.resolve(ANSWERS[method] ?? {})));
    await openTab("Activity");

    expect(tabs()).not.toContain("Activity");
    expect(screen.queryByText(/Couldn't read the activity/)).toBeNull();
  });
});

describe("each part of the section", () => {
  it("draws no switch without plugin.enable, in the list or on the page", async () => {
    await showList(without("plugin.enable"));
    expect(screen.queryByRole("switch")).toBeNull();
    await person().click(screen.getByRole("button", { name: "ntfy" }));
    settle();

    expect(screen.queryByRole("switch")).toBeNull();
  });

  it("draws Install from file… only with plugin.inspect and plugin.install", async () => {
    await showList(without("plugin.install"));

    expect(buttons(/^Install from file/)).toEqual([]);
  });

  it("offers Install from file… when both are served", async () => {
    await showList(SERVED);

    expect(buttons(/^Install from file/).length).toBe(1);
  });

  it("draws Uninstall… only with plugin.uninstall", async () => {
    await showPage(without("plugin.uninstall"));

    expect(buttons(/^Uninstall/)).toEqual([]);
  });

  it("draws Update only with plugin.update", async () => {
    await showPage(without("plugin.update"));
    expect(buttons(/^Update to/)).toEqual([]);
  });

  it("offers Update when plugin.update is served", async () => {
    await showPage(SERVED);

    expect(buttons(/^Update to 2.0.0/).length).toBe(1);
  });

  it("draws Run now only with plugin.run", async () => {
    await showPage(without("plugin.run"));
    await openTab("Activity");

    expect(screen.getByText("check")).toBeTruthy();
    expect(buttons(/^Run check now/)).toEqual([]);
  });

  it("offers Run now when plugin.run is served", async () => {
    await showPage(SERVED);
    await openTab("Activity");

    expect(buttons(/^Run check now/).length).toBe(1);
  });
});

describe("the Permissions tab", () => {
  it("shows each state with no buttons, disabled or not, and says so, without plugin.grant", async () => {
    await showPage(without("plugin.grant"));
    await openTab("Permissions");

    expect(screen.getByText("ntfy.sh · Medium risk")).toBeTruthy();
    expect(buttons(/^(Revoke|Allow)/)).toEqual([]);
    expect(screen.getByText(wholeText("This Bitwire engine can't change permissions. Update Bitwire, or remove ntfy to take them all away."))).toBeTruthy();
  });

  it("draws the buttons and no such line when grant and revoke are served", async () => {
    await showPage(SERVED);
    await openTab("Permissions");

    expect(buttons(/^Revoke/).length).toBe(1);
    expect(screen.queryByText(wholeText(/can't change permissions/))).toBeNull();
  });
});
