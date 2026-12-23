// A plugin's settings form refuses what its own field checks refuse, by
// pointer and keyboard (PLUGINS §7.5). Each test's order is the gated
// gateway's answers, in the order the section asks.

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

  it("refuses a saved map value longer than 4,096 characters, naming its key, and sends nothing", async () => {
    const { plugins } = await openPage({ id: "mirrors", name: "Mirror Finder", document: { version: 1, settings: [{ id: "headers", type: "map", label: "Headers" }] }, settings: { headers: { Accept: "*/*", Cookie: "c".repeat(4_097) } } });
    await person().click(screen.getByRole("button", { name: "Save" }));
    expect(screen.getByText(/longer than/).textContent).toBe("The value of key 2 is longer than 4,096 characters.");
    expect(plugins.waiting("setSettings")).toEqual([]);
  });

  it("says a check that would pass the field's budget of pattern steps costs too much, and sends nothing", async () => {
    const { plugins } = await openPage(listPlugin("(a|aa){41}x$", Array.from({ length: 16 }, () => `${"a".repeat(1_000)}x`)));
    await person().click(screen.getByRole("button", { name: "Save" }));
    const alert = screen.getByText(/^Checking these entries against the plugin's pattern/);
    expect(alert.textContent).toBe(`Checking these entries against the plugin's pattern takes more than ${PATTERN_BOUNDS.fieldSteps.toLocaleString("en")} steps, the most Bitwire spends on one field. Use fewer or shorter entries.`);
    expect(plugins.waiting("setSettings")).toEqual([]);
  });
});
