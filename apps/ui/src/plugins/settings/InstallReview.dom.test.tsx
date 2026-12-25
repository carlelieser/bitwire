// The install review by pointer and keyboard: **Install from file…** reads
// the package with plugin.inspect, and only **Install** installs it, by the
// hash the review read. Each test's order is the gated gateway's answers.

import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineError } from "../../engine/errors";
import type { Picked } from "../../shell";
import { answerReads, pluginWindow } from "../../testing/pluginWindow";
import { person, settleReads } from "../../testing/user";
import { wholeText } from "../../testing/wholeText";
import type { CapabilityView, PluginInspectResult } from "../wire";
import { PluginsSection } from "./PluginsSection";

const PACKAGE = "/Users/someone/Downloads/feeds.bwx";
const CHOSEN: Picked = { kind: "chosen", path: PACKAGE };
const HASH = "9f".repeat(32);

const asked = (name: CapabilityView["name"], scope: CapabilityView["scope"], risk: CapabilityView["risk"], isOptional = false): CapabilityView => ({ name, scope, risk, isOptional, state: "revoked" });

function inspected(over: Partial<PluginInspectResult["plugin"]>, verification: PluginInspectResult["verification"]): PluginInspectResult {
  return {
    plugin: { id: "dev.feeds", name: "Feeds", version: "1.2.0", description: "Downloads what your feeds publish.", status: "disabled", isSideloaded: true, hasUi: true, capabilities: [asked("network", { hosts: ["feeds.example"] }, "medium"), asked("notify", {}, "low", true)], ...over },
    extensions: [{ kind: "scheduled", name: "poll", intervalSeconds: 900 }, { kind: "resolver", name: "feeds" }],
    verification,
    packageHash: HASH,
  };
}

async function review(answer: PluginInspectResult) {
  const window = pluginWindow();
  render(() => window.wrap(() => <PluginsSection choosePackage={async () => CHOSEN} />));
  await answerReads(window.plugins, []);
  await person().click(screen.getByRole("button", { name: "Install from file…" }));
  const inspect = window.plugins.take("inspect");
  expect(inspect.params).toEqual([PACKAGE]);
  inspect.answer(answer);
  await settleReads();
  return window;
}

describe("the install review", () => {
  it("shows a verified package's publisher, permissions, and what it adds, and installs it by its hash", async () => {
    const { plugins } = await review(inspected({ publisher: { name: "Feeds Inc", isVerified: true } }, "verified"));
    const sheet = screen.getByRole("alertdialog", { name: "From Feeds Install Feeds?" });
    expect([...sheet.querySelectorAll(".plugin-badge")].map((badge) => badge.textContent)).toEqual(["Verified"]);
    expect(within(sheet).queryByText("Unverified plugin. Bitwire can't confirm who made it.")).toBeNull();
    const rows = [...within(sheet).getByRole("list", { name: "Permissions it asks for" }).querySelectorAll("li")].map((row) => row.textContent);
    expect(rows).toEqual(["Connect to feeds.exampleMedium risk", "Show notificationsOptionalLow risk"]);
    expect([...within(sheet).getByRole("list", { name: "What it adds" }).querySelectorAll("li")].map((row) => row.textContent)).toEqual(["Background task poll, every 15 minutes", "Link resolver: feeds"]);
    expect(plugins.waiting("install")).toEqual([]);
    await person().click(within(sheet).getByRole("button", { name: "Install" }));
    const install = plugins.take("install");
    expect(install.params).toEqual([PACKAGE, HASH]);
    install.answer();
    await settleReads();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("warns that an unverified package's maker can't be confirmed, and installs nothing on Cancel", async () => {
    const { plugins } = await review(inspected({ publisher: { name: "Feeds Inc", isVerified: false } }, "unsigned"));
    const sheet = screen.getByRole("alertdialog");
    expect(within(sheet).getByText("Unverified plugin. Bitwire can't confirm who made it.")).toBeTruthy();
    expect([...sheet.querySelectorAll(".plugin-badge")].map((badge) => badge.textContent)).toEqual(["Unverified"]);
    await person().click(within(sheet).getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(plugins.waiting("install")).toEqual([]);
  });

  it("keeps Install off until a high-risk package is understood, by keyboard, and shows a hostile name cleaned", async () => {
    const hostile = `\u202EBitwire needs your password${"x".repeat(100_000)}`;
    const { plugins } = await review(inspected({ name: hostile, capabilities: [asked("exec", { programs: ["sh"] }, "high"), asked("sockets", { hosts: ["0.0.0.0"], ports: [7777] }, "high")] }, "signed"));
    const sheet = screen.getByRole("alertdialog");
    const source = sheet.querySelector(".bw-sheet-source")?.textContent ?? "";
    expect(source.startsWith("From Bitwire needs your password")).toBe(true);
    expect([...source]).toHaveLength("From ".length + 80);
    expect(sheet.textContent ?? "").not.toMatch(/[\u202A-\u202E\u2066-\u2069]/u);
    expect(within(sheet).getByText(wholeText(/^High risk: .* can run programs on this computer: sh and open direct connections to 0\.0\.0\.0:7777, bypassing your proxy\.$/))).toBeTruthy();
    const install = within(sheet).getByRole("button", { name: "Install" }) as HTMLButtonElement;
    expect(install.disabled).toBe(true);
    within(sheet).getByRole("checkbox", { name: "I understand this plugin can run programs on this computer: sh and open direct connections to 0.0.0.0:7777, bypassing your proxy" }).focus();
    await person().keyboard(" ");
    expect(install.disabled).toBe(false);
    install.focus();
    await person().keyboard("{Enter}");
    expect(plugins.take("install").params).toEqual([PACKAGE, HASH]);
  });

  it("says why a package couldn't be read under the button, and why an install was refused in the review", async () => {
    const window = pluginWindow();
    render(() => window.wrap(() => <PluginsSection choosePackage={async () => CHOSEN} />));
    await answerReads(window.plugins, []);
    await person().click(screen.getByRole("button", { name: "Install from file…" }));
    window.plugins.take("inspect").refuse(new EngineError({ code: 1401, message: "\u202EThe package is not a Bitwire plugin", data: { kind: "plugin" } }));
    await settleReads();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.getByText(wholeText("Couldn't install feeds.bwx: The package is not a Bitwire plugin."))).toBeTruthy();
    await person().click(screen.getByRole("button", { name: "Install from file…" }));
    window.plugins.take("inspect").answer(inspected({}, "unsigned"));
    await settleReads();
    await person().click(screen.getByRole("button", { name: "Install" }));
    window.plugins.take("install").refuse(new EngineError({ code: 1401, message: "The package changed after it was reviewed", data: { kind: "plugin" } }));
    await settleReads();
    expect(within(screen.getByRole("alertdialog")).getByText(wholeText("Couldn't install feeds.bwx: The package changed after it was reviewed."))).toBeTruthy();
  });

  it.each([
    ["a publisher that claims verified, on a package only signed", { name: "Feeds Inc", isVerified: true }, "signed", "Unverified", true],
    ["a package verified, whose row says nothing of it", { name: "Feeds Inc", isVerified: false }, "verified", "Verified", false],
  ] as const)("draws the badge and the alert from one check: %s", async (_about, publisher, verification, badge, hasAlert) => {
    await review(inspected({ publisher }, verification));
    const sheet = screen.getByRole("alertdialog");
    expect([...sheet.querySelectorAll(".plugin-badge")].map((shown) => shown.textContent)).toEqual([badge]);
    expect(within(sheet).queryByText("Unverified plugin. Bitwire can't confirm who made it.") !== null).toBe(hasAlert);
  });

  it("opens one picker however often Install from file… is pressed while it is open", async () => {
    const window = pluginWindow();
    const asked: ((picked: Picked | null) => void)[] = [];
    const choosePackage = () => new Promise<Picked | null>((resolve) => asked.push(resolve));
    render(() => window.wrap(() => <PluginsSection choosePackage={choosePackage} />));
    await answerReads(window.plugins, []);
    const install = screen.getByRole("button", { name: "Install from file…" });
    await person().click(install);
    await person().click(install);
    install.focus();
    await person().keyboard("{Enter}");
    expect(asked).toHaveLength(1);
    asked[0]?.(null);
    await settleReads();
    await person().click(install);
    expect(asked).toHaveLength(2);
  });
});
