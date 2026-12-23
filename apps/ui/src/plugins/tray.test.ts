// The tray's Plugins submenu as the window builds it, and what choosing an
// item does. Nothing here waits: each step is a call the test makes, and the
// shell's answers are the promises the test holds.

import { describe, expect, it } from "vitest";

import { type Contributor } from "./surfaces";
import { TRAY_ITEMS, TrayPlugins, type TrayGroup, trayMenu } from "./tray";
import type { GlobalAction } from "./schema";
import { EMPTY_DESCRIPTION } from "./schema";

function plugin(id: string, name: string, globalActions: GlobalAction[]): Contributor {
  return { id, name, description: { ...EMPTY_DESCRIPTION, globalActions }, settings: {} };
}

const tray = (id: string, label: string): GlobalAction => ({ id, label, placement: "tray" });

const labelsOf = (menu: ReturnType<typeof trayMenu>) => menu.map((group) => ({ name: group.name, items: group.items.map((item) => item.label) }));

describe("trayMenu", () => {
  it("lists a plugin's tray actions under its name and leaves out the palette's", () => {
    const menu = trayMenu([plugin("gh", "GitHub", [tray("check", "Check now"), { id: "show", label: "Show", placement: "palette" }]), plugin("quiet", "Quiet", [{ id: "x", label: "X", placement: "palette" }])]);
    expect(labelsOf(menu)).toEqual([{ name: "GitHub", items: ["Check now"] }]);
    expect(menu[0]?.items[0]?.call).toEqual({ pluginId: "gh", pluginName: "GitHub", actionId: "check", label: "Check now", jobIds: [] });
  });

  it("is empty without plugins, and for plugins with no tray action", () => {
    expect(trayMenu([])).toEqual([]);
    expect(trayMenu([plugin("gh", "GitHub", [])])).toEqual([]);
  });

  it("cleans names and labels as every surface does, and drops what is empty", () => {
    const menu = trayMenu([plugin("gh", "\u202EGit\nHub\u202C", [tray("a", "\u202Efdp.exe\u202C"), tray("b", "\u200B  "), tray("c", "x".repeat(500))]), plugin("bad", "\u200B", [tray("d", "Hidden")])]);
    expect(menu.map((group) => group.name)).toEqual(["GitHub"]);
    const labels = menu[0]?.items.map((item) => item.label) ?? [];
    expect(labels).toHaveLength(2);
    expect(labels[0]).toBe("fdp.exe");
    expect([...(labels[1] ?? "")]).toHaveLength(80);
  });

  it("lists at most the bounded number of actions", () => {
    const many = Array.from({ length: TRAY_ITEMS + 5 }, (_, index) => tray(`a${index}`, `Action ${index}`));
    const menu = trayMenu([plugin("one", "One", many.slice(0, 20)), plugin("two", "Two", many.slice(20))]);
    expect(menu.flatMap((group) => group.items)).toHaveLength(TRAY_ITEMS);
  });
});

/** A shell that answers each list with the tokens `keep` picks, once the test lets it. */
function setup() {
  const sent: TrayGroup[][] = [];
  const ran: string[] = [];
  const toasted: string[] = [];
  const answers: { resolve: (kept: string[]) => void; reject: () => void }[] = [];
  const publish = (groups: TrayGroup[]) => {
    sent.push(groups);
    return new Promise<string[]>((resolve, reject) => answers.push({ resolve, reject: () => reject(new Error("refused")) }));
  };
  const plugins = new TrayPlugins({ publish, run: (call) => void ran.push(`${call.pluginId}/${call.actionId}`), toast: (message) => void toasted.push(message) });
  /** Sends the menu and has the shell keep every token it was sent. */
  const show = async (...list: Contributor[]) => {
    const update = plugins.update(trayMenu(list));
    answers.at(-1)?.resolve((sent.at(-1) ?? []).flatMap((group) => group.items.map((item) => item.token)));
    await update;
  };
  return { plugins, sent, ran, toasted, answers, show };
}

const GITHUB = plugin("gh", "GitHub", [tray("check", "Check now")]);
const NO_LONGER = "That Plugins menu item is no longer available.";

describe("TrayPlugins", () => {
  it("tells the shell of a menu once, and again when it changes", async () => {
    const { show, sent } = setup();
    await show(GITHUB);
    await show(GITHUB);
    await show();
    expect(sent).toEqual([[{ name: "GitHub", items: [{ token: "1.0", label: "Check now" }] }], []]);
  });

  it("numbers the tokens of each list from its generation and counts across its plugins", async () => {
    const { show, sent } = setup();
    await show(GITHUB, plugin("ntfy", "ntfy", [tray("a", "A"), tray("b", "B")]));
    await show(GITHUB);
    expect(sent.map((groups) => groups.flatMap((group) => group.items.map((item) => item.token)))).toEqual([["1.0", "1.1", "1.2"], ["2.0"]]);
  });

  it("sends the same text under another plugin as a new list, since its action is another", async () => {
    const { plugins, show, sent, ran } = setup();
    await show(plugin("one", "Same", [tray("go", "Go")]));
    await show(plugin("two", "Same", [tray("go", "Go")]));
    plugins.choose("2.0");
    expect(sent).toHaveLength(2);
    expect(ran).toEqual(["two/go"]);
  });

  it("runs the action a chosen token of the current list stands for", async () => {
    const { plugins, show, ran } = setup();
    await show(GITHUB);
    plugins.choose("1.0");
    expect(ran).toEqual(["gh/check"]);
  });

  it("says so for a token of an earlier list, even one whose text is listed again, and runs nothing", async () => {
    const { plugins, show, ran, toasted } = setup();
    await show(GITHUB);
    await show(GITHUB, plugin("ntfy", "ntfy", [tray("a", "A")]));
    plugins.choose("1.0");
    expect(ran).toEqual([]);
    expect(toasted).toEqual([NO_LONGER]);
    plugins.choose("2.0");
    expect(ran).toEqual(["gh/check"]);
  });

  it("says so for an item whose plugin left the list, and for a token never sent", async () => {
    const { plugins, show, ran, toasted } = setup();
    await show(GITHUB);
    await show();
    plugins.choose("1.0");
    plugins.choose("evil/steal");
    plugins.choose("2.0");
    expect(ran).toEqual([]);
    expect(toasted).toEqual([NO_LONGER, NO_LONGER, NO_LONGER]);
  });

  it("runs only the tokens the shell kept: one it dropped is not available", async () => {
    const { plugins, answers, ran, toasted } = setup();
    const update = plugins.update(trayMenu([plugin("gh", "GitHub", [tray("a", "A"), tray("b", "B")])]));
    answers[0]?.resolve(["1.1"]);
    await update;
    plugins.choose("1.0");
    plugins.choose("1.1");
    expect(ran).toEqual(["gh/b"]);
    expect(toasted).toEqual([NO_LONGER]);
  });

  it("does not take a token the shell kept that was never sent", async () => {
    const { plugins, answers, ran, toasted } = setup();
    const update = plugins.update(trayMenu([GITHUB]));
    answers[0]?.resolve(["1.0", "1.7"]);
    await update;
    plugins.choose("1.7");
    expect(ran).toEqual([]);
    expect(toasted).toEqual([NO_LONGER]);
  });

  it("accepts no token of a list until the shell has answered for it", async () => {
    const { plugins, show, answers, ran, toasted } = setup();
    await show(GITHUB);
    const update = plugins.update(trayMenu([plugin("gh", "GitHub", [tray("other", "Other")])]));
    plugins.choose("1.0");
    plugins.choose("2.0");
    expect(ran).toEqual([]);
    answers[1]?.resolve(["2.0"]);
    await update;
    plugins.choose("2.0");
    expect(ran).toEqual(["gh/other"]);
    expect(toasted).toEqual([NO_LONGER, NO_LONGER]);
  });

  it("ignores the answer to a list that a later one replaced", async () => {
    const { plugins, answers, ran } = setup();
    const first = plugins.update(trayMenu([GITHUB]));
    const second = plugins.update(trayMenu([plugin("gh", "GitHub", [tray("other", "Other")])]));
    answers[1]?.resolve(["2.0"]);
    await second;
    answers[0]?.resolve(["1.0"]);
    await first;
    plugins.choose("1.0");
    plugins.choose("2.0");
    expect(ran).toEqual(["gh/other"]);
  });

  it("says so when the shell refuses the list, accepts nothing of it, and sends it again at the next update", async () => {
    const { plugins, answers, sent, toasted, ran } = setup();
    const refused = plugins.update(trayMenu([GITHUB]));
    answers[0]?.reject();
    await refused;
    plugins.choose("1.0");
    const again = plugins.update(trayMenu([GITHUB]));
    answers[1]?.resolve(["2.0"]);
    await again;
    plugins.choose("2.0");
    expect(toasted).toEqual(["The tray's Plugins menu couldn't be updated.", NO_LONGER]);
    expect(sent).toHaveLength(2);
    expect(ran).toEqual(["gh/check"]);
  });
});
