// The tray's Plugins submenu through the preview's fake shell, which records
// what the real one would draw: what the main window sends, and what choosing
// an item runs. Order is the gated gateway's answers.

import { render, screen } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { toasts } from "../components";
import { plain } from "../i18n";
import { EngineError } from "../engine/errors";
import { createFakeShell } from "../preview/shell";
import { SCENARIOS } from "../preview/scenario";
import { answerReads, type FakePlugin, pluginWindow } from "../testing/pluginWindow";
import { person, settle, settleReads } from "../testing/user";
import { PluginsProvider, usePlugins } from "./context";
import { followTray } from "./followTray";

const CHANNEL = { postMessage: () => undefined, addEventListener: () => undefined, removeEventListener: () => undefined };

const GITHUB: FakePlugin = {
  id: "gh",
  name: "GitHub Releases",
  document: { version: 1, globalActions: [{ id: "open", label: "Open releases", placement: "tray" }, { id: "check", label: "Check", placement: "palette" }] },
};

afterEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

function fakeShell() {
  const scenario = SCENARIOS.all;
  return createFakeShell({ desktop: scenario.desktop, leftOver: scenario.leftOver, channel: CHANNEL, addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, []);
}

function Follow(props: { shell: ReturnType<typeof fakeShell> }) {
  followTray(usePlugins(), props.shell.shell);
  return null;
}

function mount(list: FakePlugin[]) {
  const window = pluginWindow();
  const fake = fakeShell();
  const { unmount } = render(() => window.wrap(() => <Follow shell={fake} />));
  return { window, fake, unmount, loaded: () => answerReads(window.plugins, list) };
}

describe("the tray's Plugins submenu", () => {
  it("lists the actions plugins place in the tray, once their descriptions are in", async () => {
    const { fake, loaded } = mount([GITHUB]);
    expect(fake.tray.plugins()).toEqual([]);
    await loaded();
    expect(fake.tray.plugins()).toEqual([{ name: "GitHub Releases", items: [{ token: expect.stringMatching(/^\d+\.0$/) as string, label: "Open releases" }] }]);
  });

  it("empties the submenu when the window goes away", async () => {
    const { fake, loaded, unmount } = mount([GITHUB]);
    await loaded();
    expect(fake.tray.plugins()).toHaveLength(1);
    unmount();
    expect(fake.tray.plugins()).toEqual([]);
  });

  it("runs a chosen item through the runner: the link it returns asks first, then opens", async () => {
    const { window, fake, loaded } = mount([GITHUB]);
    await loaded();
    expect(fake.tray.choose("Open releases")).toBe(true);
    window.plugins.take("invoke").answer({ effects: [{ kind: "openUrl", url: "https://example.com/releases" }] });
    await settleReads();
    await person().click(screen.getByRole("button", { name: "Open" }));
    await settleReads();
    expect(window.opened).toEqual(["https://example.com/releases"]);
  });

  it("follows plugin.changed: a plugin turned off leaves the submenu", async () => {
    const { window, fake, loaded } = mount([GITHUB]);
    await loaded();
    window.plugins.emit({ seq: 1, id: "gh", change: "disabled" });
    window.plugins.take("list").answer({ plugins: [{ id: "gh", name: "GitHub Releases", version: "1.0.0", description: "", status: "disabled", isSideloaded: false, hasUi: true, capabilities: [] }], canSideload: true });
    await settleReads();
    expect(fake.tray.plugins()).toEqual([]);
  });

  it("says what the engine said when the chosen plugin was turned off meanwhile", async () => {
    const { window, fake, loaded } = mount([GITHUB]);
    await loaded();
    fake.tray.choose("Open releases");
    window.plugins.take("invoke").refuse(new EngineError({ code: 1401, message: "GitHub Releases is turned off", data: { kind: "plugin", pluginId: "gh" } as never }));
    await settleReads();
    settle();
    expect(toasts.items.map((toast) => plain(toast.message))).toEqual(["GitHub Releases couldn't run Open releases: GitHub Releases is turned off."]);
  });

  it("sends the shell nothing when the engine has no plugins", () => {
    const fake = fakeShell();
    const calls: string[] = [];
    const shell = { ...fake.shell, setTrayPlugins: async () => (calls.push("set"), []) };
    render(() => (
      <PluginsProvider>
        <Follow shell={{ ...fake, shell }} />
      </PluginsProvider>
    ));
    expect(calls).toEqual([]);
  });
});
