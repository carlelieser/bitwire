import { render, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { createClientSettingsFor } from "./apply";
import { sectionsFor } from "./catalog";
import { SettingsWindow } from "./SettingsWindow";

// FEATURES F-5.1 "Settings": General, Appearance, Notifications, Downloads, Connections, Limits, Proxies, Browser integration, Categories, Privacy, Plugins, Remote access, Advanced; the sections built so far.
const BUILT_ORDER = ["General", "Appearance", "Notifications", "Downloads", "Connections", "Limits", "Proxies", "Categories", "Advanced"];

const channels: BroadcastChannel[] = [];

afterEach(() => channels.splice(0).forEach((channel) => channel.close()));

async function open() {
  const scenario = SCENARIOS["all"];
  const transport = new FakeTransport(new FakeEngine(scenario, 1_800_000_000), scenario.connection);
  const channel = new BroadcastChannel("section-order");
  channels.push(channel);
  const { shell } = createFakeShell({ desktop: scenario.desktop, leftOver: scenario.leftOver, channel, addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, []);
  render(() => {
    const client = createClientSettingsFor(shell);
    return <SettingsWindow transport={transport} shell={shell} client={client} />;
  });
  return within(await screen.findByRole("navigation", { name: "Settings sections" }));
}

describe("the Settings window's section list", () => {
  it("follows the order of FEATURES F-5.1, with only the sections that are built", async () => {
    const nav = await open();

    expect(nav.getAllByRole("button").map((button) => button.textContent)).toEqual(BUILT_ORDER);
  });

  it("puts Plugins after Categories and before Advanced when the engine has plugins", () => {
    const labels = sectionsFor("macOS", true).map((section) => section.label);

    expect(labels).toEqual(["General", "Appearance", "Notifications", "Downloads", "Connections", "Limits", "Proxies", "Categories", "Plugins", "Advanced"]);
  });

  it("puts Proxies between Limits and Categories, where F-5.1 does", () => {
    const labels = sectionsFor("macOS").map((section) => section.label);

    expect(labels.slice(labels.indexOf("Limits"), labels.indexOf("Categories") + 1)).toEqual(["Limits", "Proxies", "Categories"]);
  });

  it("starts on General", async () => {
    const nav = await open();

    expect(nav.getByRole("button", { name: "General" }).getAttribute("aria-current")).toBe("page");
  });
});
