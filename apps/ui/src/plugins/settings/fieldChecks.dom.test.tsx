// A plugin's settings form refuses what its own field checks refuse, by
// pointer and keyboard (PLUGINS §7.5). Each test's order is the gated
// gateway's answers, in the order the section asks.

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { answerReads, type FakePlugin, pluginWindow } from "../../testing/pluginWindow";
import { person, settle } from "../../testing/user";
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
});
