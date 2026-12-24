import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { createClientSettingsFor } from "./apply";
import { SettingsWindow } from "./SettingsWindow";

// FEATURES F-5.1 "Settings": General, Appearance, Notifications, Downloads, Connections, Limits, Proxies, Browser integration, Categories, Privacy, Plugins, Remote access, Advanced; the sections built so far.
const BUILT_ORDER = ["General", "Appearance", "Notifications", "Downloads", "Connections", "Limits", "Categories", "Advanced"];

async function open() {
  const scenario = SCENARIOS["all"];
  const transport = new FakeTransport(new FakeEngine(scenario, 1_800_000_000), scenario.connection);
  const { shell } = createFakeShell({ desktop: scenario.desktop, leftOver: scenario.leftOver, channel: new BroadcastChannel("section-order"), addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, []);
  render(() => <SettingsWindow transport={transport} shell={shell} client={createClientSettingsFor(shell)} />);
  return within(await screen.findByRole("navigation", { name: "Settings sections" }));
}

describe("the Settings window's section list", () => {
  it("follows the order of FEATURES F-5.1, with only the sections that are built", async () => {
    const nav = await open();

    expect(nav.getAllByRole("button").map((button) => button.textContent)).toEqual(BUILT_ORDER);
  });

  it("starts on General", async () => {
    const nav = await open();

    expect(nav.getByRole("button", { name: "General" }).getAttribute("aria-current")).toBe("page");
  });
});
