// A plugin's settings form refuses what its own field checks refuse, by
// pointer and keyboard (PLUGINS §7.5); a saved value that breaks a rule
// added after it was saved shows its problem but stops no save of the other
// fields. Each test's order is the gated gateway's answers, in the order the
// section asks.

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { answerReads, type FakePlugin, pluginWindow } from "../../testing/pluginWindow";
import { person, settle } from "../../testing/user";
import { PATTERN_BOUNDS } from "../patternMatch";
import { PluginsSection } from "./PluginsSection";

const NTFY: FakePlugin = {
  id: "ntfy",
  name: "ntfy",
  document: { version: 1, settings: [{ id: "server", type: "url", label: "Server", grant: "network" }, { id: "token", type: "secret", label: "Token" }] },
  settings: { server: "https://ntfy.sh", token: false },
  view: { capabilities: [{ name: "network", scope: { fieldHosts: [{ fieldId: "server", host: "ntfy.sh" }] }, risk: "medium", isOptional: false, state: "granted" }] },
};

async function openPage(plugin: FakePlugin) {
  const window = pluginWindow();
  render(() => window.wrap(() => <PluginsSection choosePackage={async () => null} />));
  await answerReads(window.plugins, [plugin]);
  await person().click(screen.getByRole("button", { name: plugin.name }));
  settle();
  return window;
}

/** A plugin with one list field whose entries `pattern` checks, and the value the engine saved for it. */
const listPlugin = (pattern: string, saved: string[]): FakePlugin => ({
  id: "mirrors",
  name: "Mirror Finder",
  document: { version: 1, settings: [{ id: "hosts", type: "list", label: "Hosts", pattern, maxItems: 1_000 }] },
  settings: { hosts: saved },
});

const messageOf = (control: HTMLElement) => document.getElementById(control.getAttribute("aria-describedby")?.split(" ")[0] ?? "")?.textContent;

describe("a plugin's own field checks", () => {
  it("refuses a user name and password in a url field, pointing to the secret field, and sends nothing", async () => {
    const { plugins } = await openPage(NTFY);
    const user = person();
    const server = screen.getByRole("textbox", { name: "Server" });
    await user.clear(server);
    await user.type(server, "https://u:token@ntfy.example/");
    await user.keyboard("{Enter}");
    expect(server.getAttribute("aria-invalid")).toBe("true");
    expect(messageOf(server)).toContain("Take the user name and password out of the address. Enter them in the plugin's password or token field instead.");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(plugins.waiting("setSettings")).toEqual([]);
  });

  it("loads 1,000 saved entries of 17 characters and saves them again unchanged", async () => {
    const saved = Array.from({ length: 1_000 }, (_, index) => `entry-${String(index).padStart(11, "0")}`);
    const { plugins } = await openPage(listPlugin("^[a-z]+-[0-9]+$", saved));
    await person().click(screen.getByRole("button", { name: "Save" }));
    expect(plugins.take("setSettings").params).toEqual(["mirrors", { hosts: saved }]);
  });

  it("shows a saved map value longer than 4,096 characters as too long, naming its key, from the start", async () => {
    await openPage({ id: "mirrors", name: "Mirror Finder", document: { version: 1, settings: [{ id: "headers", type: "map", label: "Headers" }] }, settings: { headers: { Accept: "*/*", Cookie: "c".repeat(4_097) } } });
    expect(screen.getByText(/longer than/).textContent).toBe("The value of key 2 is longer than 4,096 characters.");
  });

  it("says a check that would pass the field's budget of pattern steps costs too much", async () => {
    await openPage(listPlugin("(a|aa){41}x$", Array.from({ length: 16 }, () => `${"a".repeat(1_000)}x`)));
    const alert = screen.getByText(/^Checking these entries against the plugin's pattern/);
    expect(alert.textContent).toBe(`Checking these entries against the plugin's pattern takes more than ${PATTERN_BOUNDS.fieldSteps.toLocaleString("en")} steps, the most Bitwire spends on one field. Use fewer or shorter entries.`);
  });

  it("saves the other fields past a saved value a later rule refuses, which stays as saved until it is edited", async () => {
    const { plugins } = await openPage({ id: "mirrors", name: "Mirror Finder", document: { version: 1, settings: [{ id: "region", type: "select", label: "Region", options: ["eu", "us"] }, { id: "note", type: "string", label: "Note" }] }, settings: { region: "af", note: "old" } });
    const user = person();
    expect(messageOf(document.getElementById("plugin-settings-mirrors-region") as HTMLElement)).toBe("Choose one of the options.");
    const note = screen.getByRole("textbox", { name: "Note" });
    await user.clear(note);
    await user.type(note, "new");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(plugins.take("setSettings").params).toEqual(["mirrors", { note: "new" }]);
  });

  it("stops a save once the person edits the refused saved value and it still fails", async () => {
    const { plugins } = await openPage(listPlugin("^[a-z]+$", ["ok", "Bad"]));
    const user = person();
    const second = screen.getByRole("textbox", { name: "Hosts 2" });
    await user.type(second, "der");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(screen.getByText("Entry 2 isn't in the form the plugin expects.")).toBeTruthy();
    expect(plugins.waiting("setSettings")).toEqual([]);
  });

  it("shows a saved address the engine took the user name and password out of, with a note, and saves it cleaned", async () => {
    const { plugins } = await openPage({ ...NTFY, settings: { server: "https://ntfy.sh/", token: false }, userInfoRemoved: ["server"] });
    const server = screen.getByRole("textbox", { name: "Server" }) as HTMLInputElement;
    expect([server.value, server.getAttribute("aria-invalid"), messageOf(server)]).toEqual(["https://ntfy.sh/", "false", "Bitwire took the user name and password out of this address. Enter them in the plugin's password or token field."]);
    await person().click(screen.getByRole("button", { name: "Save" }));
    expect(plugins.take("setSettings").params).toEqual(["ntfy", { server: "https://ntfy.sh/" }]);
  });
});
