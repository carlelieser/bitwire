// The Settings window and the plugins it is given: the Plugins section
// follows the methods the engine lists when it connects (A-103).

import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { EngineInfo } from "../engine/transport";
import { engineGateway } from "../plugins/engineGateway";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { person, settleReads } from "../testing/user";
import { createClientSettingsFor } from "./apply";
import { SettingsWindow } from "./SettingsWindow";

const WITHOUT_UI = ["plugin.disable", "plugin.enable", "plugin.grant", "plugin.inspect", "plugin.install", "plugin.list", "plugin.logs", "plugin.revoke", "plugin.uninstall"];
const WITH_UI = [...WITHOUT_UI, "plugin.getSettings", "plugin.invoke", "plugin.options", "plugin.setSettings", "plugin.ui"].sort();

/** Says each connect's own list, as an engine replaced under the window would. */
class Relisting extends FakeTransport {
  constructor(
    engine: FakeEngine,
    private readonly lists: string[][],
  ) {
    super(engine, SCENARIOS["plugins-engine"].connection);
  }

  override async connect(): Promise<EngineInfo> {
    const info = await super.connect();
    return { ...info, methods: this.lists.shift() ?? [] };
  }
}

function open(lists: string[][], section?: string) {
  const scenario = SCENARIOS["plugins-engine"];
  const transport = new Relisting(new FakeEngine(scenario, 1_800_000_000), lists);
  const { shell } = createFakeShell({ desktop: scenario.desktop, leftOver: scenario.leftOver, channel: new BroadcastChannel("settings-window"), addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, []);
  history.replaceState(null, "", section === undefined ? "/" : `/?section=${section}`);
  render(() => {
    const client = createClientSettingsFor(shell);
    return <SettingsWindow transport={transport} shell={shell} client={client} pluginsFor={(methods) => engineGateway(transport, methods)} />;
  });
  return { transport };
}

const nav = () => within(screen.getByRole("navigation", { name: "Settings sections" }));
const sections = () => nav().getAllByRole("button").map((button) => button.textContent);

describe("the Plugins section", () => {
  it("appears once the engine has connected and listed plugin.list", async () => {
    open([WITHOUT_UI]);
    expect(sections()).not.toContain("Plugins");
    await settleReads();

    expect(sections()).toContain("Plugins");
  });

  it("is not listed by an engine that lists no plugin methods", async () => {
    open([[]]);
    await settleReads();

    expect(sections()).not.toContain("Plugins");
  });

  it("opens from the address once the engine has connected", async () => {
    open([WITHOUT_UI], "plugins");
    await settleReads();

    expect(nav().getByRole("button", { name: "Plugins" }).getAttribute("aria-current")).toBe("page");
  });

  it("is built again from a reconnect's list, which replaces the earlier gateway", async () => {
    const { transport } = open([WITHOUT_UI, WITH_UI], "plugins");
    await settleReads();
    await vi.advanceTimersByTimeAsync(400);
    await person().click(screen.getByRole("button", { name: "ntfy" }));
    await settleReads();
    expect(screen.getAllByRole("tab").map((tab) => tab.textContent)).not.toContain("Settings");

    await transport.restart();
    await vi.advanceTimersByTimeAsync(400);
    await settleReads();
    await person().click(screen.getByRole("button", { name: "ntfy" }));
    await settleReads();

    expect(screen.getAllByRole("tab").map((tab) => tab.textContent)).toContain("Settings");
  });
});
