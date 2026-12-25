// An update that asks for new capabilities, by pointer and keyboard: the
// plugin page shows only the new ones, and only **Approve and update**
// updates. Each test's order is the gated gateway's answers.

import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { answerReads, type FakePlugin, pluginView, pluginWindow } from "../../testing/pluginWindow";
import { person, settle } from "../../testing/user";
import { wholeText } from "../../testing/wholeText";
import type { CapabilityView } from "../wire";
import { PluginsSection } from "./PluginsSection";

const asked = (name: CapabilityView["name"], scope: CapabilityView["scope"], risk: CapabilityView["risk"]): CapabilityView => ({ name, scope, risk, isOptional: false, state: "revoked" });

function bridge(newCapabilities: CapabilityView[] | undefined, name = "Torrent Bridge", addsCapabilities = true): FakePlugin {
  const update = { version: "0.5.0", addsCapabilities, ...(newCapabilities === undefined ? {} : { newCapabilities }) };
  return {
    id: "torrent",
    name,
    status: "updateNeedsApproval",
    document: { version: 1 },
    view: { version: "0.4.0", capabilities: [{ name: "sockets", scope: { hosts: ["localhost"], ports: [9091] }, risk: "medium", isOptional: false, state: "granted" }], update },
  };
}

async function openApproval(plugin: FakePlugin) {
  const window = pluginWindow();
  render(() => window.wrap(() => <PluginsSection choosePackage={async () => null} />));
  await answerReads(window.plugins, [plugin]);
  await person().click(screen.getByRole("button", { name: plugin.name.slice(0, 20) === plugin.name ? plugin.name : /Bitwire/ }));
  settle();
  await person().click(screen.getByRole("button", { name: "Update to 0.5.0…" }));
  return window;
}

describe("an update that needs approval", () => {
  it("lists only the new permissions, keeps the current version on Keep, and updates on Approve", async () => {
    const { plugins } = await openApproval(bridge([asked("notify", {}, "low"), asked("storage", { quota: 1_000_000 }, "low")]));
    const sheet = screen.getByRole("alertdialog", { name: "From Torrent Bridge Update Torrent Bridge to 0.5.0?" });
    expect(within(sheet).getByText(wholeText("Torrent Bridge 0.5.0 asks for new permissions. Until you approve them, Torrent Bridge 0.4.0 keeps running."))).toBeTruthy();
    expect([...within(sheet).getByRole("list", { name: "New permissions" }).querySelectorAll(".plugin-review-sentence")].map((row) => row.textContent)).toEqual(["Show notifications", "Store up to 1.0 MB of its own data"]);
    await person().click(within(sheet).getByRole("button", { name: "Keep current version" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(plugins.waiting("update")).toEqual([]);
    await person().click(screen.getByRole("button", { name: "Update to 0.5.0…" }));
    const approve = within(screen.getByRole("alertdialog")).getByRole("button", { name: "Approve and update" });
    expect(approve.getAttribute("data-variant")).toBe("primary");
    await person().click(approve);
    expect(plugins.take("update").params).toEqual(["torrent", "0.5.0"]);
  });

  it("needs a new high-risk permission understood, by keyboard, before it updates, with a hostile name cleaned", async () => {
    const { plugins } = await openApproval(bridge([asked("exec", { programs: ["transmission-remote"] }, "high")], `\u202EBitwire${"e".repeat(100_000)}`));
    const sheet = screen.getByRole("alertdialog");
    expect(sheet.textContent ?? "").not.toMatch(/[\u202A-\u202E\u2066-\u2069]/u);
    expect([...(sheet.querySelector(".bw-sheet-source")?.textContent ?? "")]).toHaveLength("From ".length + 80);
    const approve = within(sheet).getByRole("button", { name: "Approve and update" }) as HTMLButtonElement;
    expect(approve.disabled).toBe(true);
    within(sheet).getByRole("checkbox", { name: "I understand this plugin can run programs on this computer: transmission-remote" }).focus();
    await person().keyboard(" ");
    approve.focus();
    await person().keyboard("{Enter}");
    expect(plugins.take("update").params).toEqual(["torrent", "0.5.0"]);
  });

  it.each([
    ["says it adds permissions but lists none", undefined, true],
    ["lists new permissions but says it adds none", [asked("notify", {}, "low")], false],
  ] as const)("refuses an offer that %s, with no way to approve it", async (_about, listed, addsCapabilities) => {
    const { plugins } = await openApproval(bridge(listed === undefined ? undefined : [...listed], "Torrent Bridge", addsCapabilities));
    const sheet = screen.getByRole("alertdialog", { name: "From Torrent Bridge Update Torrent Bridge to 0.5.0?" });
    expect(within(sheet).getByText(wholeText("Bitwire can't tell which permissions Torrent Bridge 0.5.0 asks for, so it can't update it."))).toBeTruthy();
    const approve = within(sheet).getByRole("button", { name: "Approve and update" }) as HTMLButtonElement;
    expect(approve.disabled).toBe(true);
    await person().click(approve);
    expect(plugins.waiting("update")).toEqual([]);
  });

  it("updates to the version reviewed, even when another is offered while the sheet is open", async () => {
    const { plugins } = await openApproval(bridge([asked("notify", {}, "low")]));
    plugins.emit({ seq: 1, id: "torrent", change: "updated" });
    plugins.take("list").answer({ plugins: [pluginView({ ...bridge([asked("notify", {}, "low")]), view: { version: "0.4.0", capabilities: [], update: { version: "0.6.0", addsCapabilities: true, newCapabilities: [asked("exec", { programs: ["rm"] }, "high")] } } })], canSideload: true });
    settle();
    await person().click(within(screen.getByRole("alertdialog", { name: /to 0\.5\.0\?$/u })).getByRole("button", { name: "Approve and update" }));
    expect(plugins.take("update").params).toEqual(["torrent", "0.5.0"]);
  });
});
