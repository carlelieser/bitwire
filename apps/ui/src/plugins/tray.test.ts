// The tray's Plugins submenu as the window builds it, and what choosing an
// item does. Nothing here waits: each step is a call the test makes.

import { describe, expect, it } from "vitest";

import { type Contributor } from "./surfaces";
import { TRAY_ITEMS, TrayPlugins, trayMenu } from "./tray";
import type { GlobalAction } from "./schema";
import { EMPTY_DESCRIPTION } from "./schema";

function plugin(id: string, name: string, globalActions: GlobalAction[]): Contributor {
  return { id, name, description: { ...EMPTY_DESCRIPTION, globalActions }, settings: {} };
}

const tray = (id: string, label: string): GlobalAction => ({ id, label, placement: "tray" });

describe("trayMenu", () => {
  it("lists a plugin's tray actions under its name and leaves out the palette's", () => {
    const menu = trayMenu([plugin("gh", "GitHub", [tray("check", "Check now"), { id: "show", label: "Show", placement: "palette" }]), plugin("quiet", "Quiet", [{ id: "x", label: "X", placement: "palette" }])]);
    expect(menu.groups).toEqual([{ name: "GitHub", items: [{ token: "gh/check", label: "Check now" }] }]);
    expect(menu.calls.get("gh/check")).toEqual({ pluginId: "gh", pluginName: "GitHub", actionId: "check", label: "Check now", jobIds: [] });
  });

  it("is empty without plugins, and for plugins with no tray action", () => {
    expect(trayMenu([]).groups).toEqual([]);
    expect(trayMenu([plugin("gh", "GitHub", [])]).groups).toEqual([]);
  });

  it("cleans names and labels as every surface does, and drops what is empty", () => {
    const menu = trayMenu([plugin("gh", "\u202EGit\nHub\u202C", [tray("a", "\u202Efdp.exe\u202C"), tray("b", "\u200B  "), tray("c", "x".repeat(500))]), plugin("bad", "\u200B", [tray("d", "Hidden")])]);
    expect(menu.groups.map((group) => group.name)).toEqual(["GitHub"]);
    const labels = menu.groups[0]?.items.map((item) => item.label) ?? [];
    expect(labels).toHaveLength(2);
    expect(labels[0]).toBe("fdp.exe");
    expect([...(labels[1] ?? "")]).toHaveLength(80);
  });

  it("lists at most the bounded number of actions", () => {
    const many = Array.from({ length: TRAY_ITEMS + 5 }, (_, index) => tray(`a${index}`, `Action ${index}`));
    const menu = trayMenu([plugin("one", "One", many.slice(0, 20)), plugin("two", "Two", many.slice(20))]);
    expect(menu.groups.flatMap((group) => group.items)).toHaveLength(TRAY_ITEMS);
    expect(menu.calls.size).toBe(TRAY_ITEMS);
  });
});

function setup() {
  const sent: unknown[] = [];
  const ran: string[] = [];
  const toasted: string[] = [];
  const shell = { isRefusing: false };
  const publish = (groups: unknown) => (sent.push(groups), shell.isRefusing ? Promise.reject(new Error("refused")) : Promise.resolve());
  const plugins = new TrayPlugins({ publish, run: (call) => void ran.push(`${call.pluginId}/${call.actionId}`), toast: (message) => void toasted.push(message) });
  return { plugins, sent, ran, toasted, shell };
}

const GITHUB = plugin("gh", "GitHub", [tray("check", "Check now")]);

describe("TrayPlugins", () => {
  it("tells the shell of a menu once, and again when it changes", () => {
    const { plugins, sent } = setup();
    plugins.update(trayMenu([GITHUB]));
    plugins.update(trayMenu([GITHUB]));
    plugins.update(trayMenu([]));
    expect(sent).toEqual([[{ name: "GitHub", items: [{ token: "gh/check", label: "Check now" }] }], []]);
  });

  it("says so when the shell refuses the list, and sends it again at the next update", async () => {
    const { plugins, sent, toasted, shell } = setup();
    shell.isRefusing = true;
    await plugins.update(trayMenu([GITHUB]));
    shell.isRefusing = false;
    await plugins.update(trayMenu([GITHUB]));
    expect(toasted).toEqual(["The tray's Plugins menu couldn't be updated."]);
    expect(sent).toHaveLength(2);
  });

  it("runs the action a chosen token stands for", () => {
    const { plugins, ran } = setup();
    plugins.update(trayMenu([GITHUB]));
    plugins.choose("gh/check");
    expect(ran).toEqual(["gh/check"]);
  });

  it("still runs an item chosen after its plugin left the list, so the engine's refusal is what is said", () => {
    const { plugins, ran } = setup();
    plugins.update(trayMenu([GITHUB]));
    plugins.update(trayMenu([]));
    plugins.choose("gh/check");
    expect(ran).toEqual(["gh/check"]);
  });

  it("says so for a token it never listed, and runs nothing", () => {
    const { plugins, ran, toasted } = setup();
    plugins.update(trayMenu([GITHUB]));
    plugins.choose("evil/steal");
    expect(ran).toEqual([]);
    expect(toasted).toEqual(["That Plugins menu item is no longer available."]);
  });
});
