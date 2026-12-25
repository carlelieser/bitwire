// Settings → Plugins by pointer and keyboard. Each test's order is the gated
// gateway's answers, in the order the section asks.

import { render, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { toasts } from "../../components";
import { plain } from "../../i18n";
import { wholeText } from "../../testing/wholeText";
import { EngineError } from "../../engine/errors";
import { answerReads, type FakePlugin, pluginWindow } from "../../testing/pluginWindow";
import { afterTypedAhead, person, settle, settleReads } from "../../testing/user";
import type { CapabilityView } from "../wire";
import { PluginsSection } from "./PluginsSection";

const PACKAGE = "/Users/someone/Downloads/feeds.bwx";

const NTFY: FakePlugin = {
  id: "ntfy",
  name: "ntfy",
  document: { version: 1, settings: [{ id: "server", type: "url", label: "Server", grant: "network", schemes: ["https"] }, { id: "topic", type: "string", label: "Topic" }] },
  settings: { server: "https://ntfy.sh", topic: "downloads" },
  view: {
    publisher: { name: "ntfy community", isVerified: false },
    homepage: "https://ntfy.sh",
    capabilities: [
      { name: "network", scope: { fieldHosts: [{ fieldId: "server", host: "ntfy.sh" }] }, risk: "medium", isOptional: false, state: "granted" },
      { name: "notify", scope: {}, risk: "low", isOptional: true, state: "revoked" },
    ],
  },
};

const FAULTED: FakePlugin = { id: "torrent", name: "Torrent Bridge", status: "faulted", document: { version: 1 } };

const LOGS = { entries: [{ at: 1_800_000_000, level: "warn", message: "<b>rate limited</b>" }], calls: 12, faults: 1, peakMemoryBytes: 2_000_000, droppedEvents: 0, tasks: [{ name: "check" }] };

afterEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

async function showSection(list: FakePlugin[], canSideload = true) {
  const window = pluginWindow();
  const chosen: string[] = [];
  const choosePackage = async () => (chosen.push("asked"), { kind: "chosen", path: PACKAGE } as const);
  render(() => window.wrap(() => <PluginsSection choosePackage={choosePackage} />));
  await answerReads(window.plugins, list, canSideload);
  return { ...window, chosen };
}

async function openPage(name: string) {
  await person().click(screen.getByRole("button", { name }));
  settle();
}

describe("the plugin list", () => {
  it("shows each status and turns a plugin off and on by keyboard", async () => {
    const { plugins } = await showSection([NTFY, FAULTED]);
    expect(screen.getByText("Turned off after repeated errors")).toBeTruthy();
    const user = person();
    screen.getByRole("switch", { name: "Turn on ntfy" }).focus();
    await user.keyboard(" ");
    expect(plugins.take("disable").params).toEqual(["ntfy"]);
    screen.getByRole("switch", { name: "Turn on Torrent Bridge" }).focus();
    await user.keyboard(" ");
    plugins.take("enable").refuse(new EngineError({ code: 1401, message: "it faulted again", data: { kind: "plugin" } }));
    await settleReads();
    expect(toasts.items.map((toast) => plain(toast.message))).toEqual(["Couldn't turn on Torrent Bridge: it faulted again."]);
  });

  it("offers no install where sideloading is off", async () => {
    await showSection([NTFY], false);
    expect(screen.queryByRole("button", { name: "Install from file…" })).toBeNull();
  });
});

describe("a plugin's page", () => {
  it("moves between tabs by keyboard and revokes and allows permissions", async () => {
    const { plugins } = await showSection([NTFY]);
    await openPage("ntfy");
    const user = person();
    screen.getByRole("tab", { name: "Settings" }).focus();
    await user.keyboard("{ArrowRight}");
    settle();
    expect(screen.getByRole("tab", { name: "Permissions" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByText("ntfy.sh · Medium risk")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Revoke Connect to the internet" }));
    expect(plugins.take("revoke").params).toEqual(["ntfy", "network"]);
    await user.click(screen.getByRole("button", { name: "Allow Show notifications" }));
    expect(plugins.take("grant").params).toEqual(["ntfy", "notify"]);
  });

  it("keeps each permission busy until its own change is answered", async () => {
    const { plugins } = await showSection([NTFY]);
    await openPage("ntfy");
    await person().click(screen.getByRole("tab", { name: "Permissions" }));
    await person().click(screen.getByRole("button", { name: "Revoke Connect to the internet" }));
    await person().click(screen.getByRole("button", { name: "Allow Show notifications" }));
    plugins.take("revoke").answer();
    await settleReads();
    expect(screen.getByRole("button", { name: "Revoke Connect to the internet" }).getAttribute("aria-busy")).not.toBe("true");
    expect(screen.getByRole("button", { name: "Allow Show notifications" }).getAttribute("aria-busy")).toBe("true");
    plugins.take("grant").answer();
    await settleReads();
    expect(screen.getByRole("button", { name: "Allow Show notifications" }).getAttribute("aria-busy")).not.toBe("true");
  });

  it("warns before allowing a revoked high-risk permission again, and allows it only once understood", async () => {
    const exec: CapabilityView = { name: "exec", scope: { programs: ["ffprobe"] }, risk: "high", isOptional: false, state: "revoked" };
    const { plugins } = await showSection([{ ...NTFY, view: { ...NTFY.view, capabilities: [exec] } }]);
    await openPage("ntfy");
    const user = person();
    await user.click(screen.getByRole("tab", { name: "Permissions" }));
    await user.click(screen.getByRole("button", { name: "Allow Run programs" }));
    const question = screen.getByRole("alertdialog", { name: "From ntfy Allow ntfy to run programs on this computer: ffprobe?" });
    expect(within(question).getByText(wholeText("High risk: ntfy can then run programs on this computer: ffprobe."))).toBeTruthy();
    const allow = within(question).getByRole("button", { name: "Allow" });
    expect(allow.getAttribute("data-variant")).toBe("primary");
    expect((allow as HTMLButtonElement).disabled).toBe(true);
    await user.click(allow);
    expect(plugins.waiting("grant")).toEqual([]);
    await afterTypedAhead();
    within(question).getByRole("checkbox", { name: "I understand this plugin can run programs on this computer: ffprobe" }).focus();
    await user.keyboard(" ");
    expect((allow as HTMLButtonElement).disabled).toBe(false);
    await user.click(allow);
    expect(plugins.take("grant").params).toEqual(["ntfy", "exec"]);
  });

  it("shows activity as text and runs a task now", async () => {
    const { plugins } = await showSection([NTFY]);
    await openPage("ntfy");
    await person().click(screen.getByRole("tab", { name: "Activity" }));
    plugins.take("logs").answer(LOGS);
    await settleReads();
    const log = screen.getByRole("list", { name: "Log" });
    expect(log.querySelector("b")).toBeNull();
    expect(within(log).getByText(/<b>rate limited<\/b>/)).toBeTruthy();
    await person().click(screen.getByRole("button", { name: "Run check now" }));
    expect(plugins.take("run").params).toEqual(["ntfy", "check"]);
  });

  it("asks before letting a url field reach a new host, and saves only once allowed", async () => {
    const { plugins } = await showSection([NTFY]);
    await openPage("ntfy");
    const user = person();
    const server = screen.getByRole("textbox", { name: "Server" });
    await user.clear(server);
    await user.type(server, "https://push.example.org");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(screen.getByText(wholeText("Allow ntfy to connect to push.example.org?"))).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(plugins.waiting("setSettings")).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Save" }));
    await user.click(screen.getByRole("button", { name: "Allow" }));
    const save = plugins.take("setSettings");
    expect(save.params).toEqual(["ntfy", { server: "https://push.example.org", topic: "downloads" }]);
    save.answer();
    await settleReads();
    expect(screen.getByRole("status").textContent).toBe("Saved.");
  });

  it("asks about a new host only once the form's own checks pass, naming a socket grant's port", async () => {
    const BRIDGE: FakePlugin = {
      id: "bridge",
      name: "Bridge",
      document: { version: 1, settings: [{ id: "daemon", type: "url", label: "Daemon", grant: "sockets", schemes: ["tcp"] }, { id: "name", type: "string", label: "Name", required: true }] },
      settings: { daemon: "tcp://nas.local:9091", name: "" },
      view: { capabilities: [{ name: "sockets", scope: { fieldHosts: [{ fieldId: "daemon", host: "nas.local", port: 9091 }] }, risk: "high", isOptional: false, state: "granted" }] },
    };
    const { plugins } = await showSection([BRIDGE]);
    await openPage("Bridge");
    const user = person();
    const daemon = screen.getByRole("textbox", { name: "Daemon" });
    await user.clear(daemon);
    await user.type(daemon, "tcp://nas.local:9092");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.getByRole("textbox", { name: "Name" }).getAttribute("aria-invalid")).toBe("true");
    await user.type(screen.getByRole("textbox", { name: "Name" }), "home");
    await user.click(screen.getByRole("button", { name: "Save" }));
    const question = screen.getByRole("alertdialog", { name: "From Bridge Allow Bridge to connect to nas.local:9092?" });
    expect(within(question).getByText(wholeText("Bridge can then reach nas.local:9092. You can revoke this in Permissions."))).toBeTruthy();
    expect(within(question).getByRole("button", { name: "Allow" }).getAttribute("data-variant")).toBe("primary");
    expect(plugins.waiting("setSettings")).toEqual([]);
    await user.click(within(question).getByRole("button", { name: "Allow" }));
    expect(plugins.take("setSettings").params).toEqual(["bridge", { daemon: "tcp://nas.local:9092", name: "home" }]);
  });

  it("does not ask about a url field that visibleWhen hides, whose value is not sent", async () => {
    const RELAY: FakePlugin = {
      id: "relay",
      name: "Relay",
      document: { version: 1, settings: [{ id: "custom", type: "bool", label: "Use my server" }, { id: "server", type: "url", label: "Server", grant: "network", visibleWhen: "settings.custom" }] },
      settings: { custom: false, server: "https://hidden.example" },
      view: { capabilities: [{ name: "network", scope: {}, risk: "medium", isOptional: false, state: "granted" }] },
    };
    const { plugins } = await showSection([RELAY]);
    await openPage("Relay");
    await person().click(screen.getByRole("button", { name: "Save" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(plugins.take("setSettings").params).toEqual(["relay", { custom: false }]);
  });

  it("shows a value the plugin refused under its field, without asking about a known host", async () => {
    const { plugins } = await showSection([NTFY]);
    await openPage("ntfy");
    await person().click(screen.getByRole("button", { name: "Save" }));
    plugins.take("setSettings").refuse(new EngineError({ code: 1104, message: "That topic is taken.", data: { kind: "invalid_input", path: "values.topic" } }));
    await settleReads();
    const topic = screen.getByRole("textbox", { name: "Topic" });
    expect(topic.getAttribute("aria-invalid")).toBe("true");
    expect(document.getElementById(topic.getAttribute("aria-describedby")?.split(" ")[0] ?? "")?.textContent).toContain("That topic is taken.");
  });

  it("offers Keep plugin, not Cancel, and uninstalls nothing when it is chosen", async () => {
    const { plugins } = await showSection([NTFY]);
    await openPage("ntfy");
    const user = person();
    await user.click(screen.getByRole("button", { name: "Uninstall…" }));
    const question = screen.getByRole("alertdialog");
    expect(within(question).queryByRole("button", { name: "Cancel" })).toBeNull();
    await user.click(within(question).getByRole("button", { name: "Keep plugin" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(plugins.waiting("uninstall")).toEqual([]);
  });

  it("uninstalls keeping saved credentials when asked, then goes back to the list", async () => {
    const { plugins } = await showSection([NTFY]);
    await openPage("ntfy");
    const user = person();
    await user.click(screen.getByRole("button", { name: "Uninstall…" }));
    await user.click(screen.getByRole("checkbox", { name: "Keep saved credentials" }));
    await user.click(screen.getByRole("button", { name: "Uninstall" }));
    const uninstall = plugins.take("uninstall");
    expect(uninstall.params).toEqual(["ntfy", true]);
    uninstall.answer();
    await settleReads();
    expect(screen.getByRole("list", { name: "Installed plugins" })).toBeTruthy();
  });
});

describe("a hostile plugin", () => {
  it("draws a log level from the fixed set only, and runs a task by its own name while showing it cleaned", async () => {
    const { plugins } = await showSection([NTFY]);
    await openPage("ntfy");
    await person().click(screen.getByRole("tab", { name: "Activity" }));
    const hostileTask = `\u202Echeck${"k".repeat(500)}`;
    plugins.take("logs").answer({ ...LOGS, entries: [{ at: 1_800_000_000, level: "error bw-sheet-source\u202E", message: "spoof" }, { at: 1_800_000_001, level: "warn", message: "w" }], tasks: [{ name: hostileTask }] });
    await settleReads();
    const entries = [...screen.getByRole("list", { name: "Log" }).querySelectorAll("li")];
    expect(entries.map((entry) => [entry.className, entry.querySelector(".plugin-log-level")?.textContent])).toEqual([
      ["plugin-log-entry plugin-log-info", "info"],
      ["plugin-log-entry plugin-log-warn", "warn"],
    ]);
    const run = screen.getByRole("button", { name: /^Run check/ });
    expect(run.getAttribute("aria-label") ?? "").not.toContain("\u202E");
    await person().click(run);
    expect(plugins.take("run").params).toEqual(["ntfy", hostileTask]);
  });

  const many = Array.from({ length: 10_000 }, (_, index) => ({ id: `f${index}`, type: "string", label: "F" }));
  const wide: CapabilityView = { name: "exec", scope: { programs: ["x".repeat(1_000_000)] }, risk: "high", isOptional: false, state: "granted" };
  const HOSTILE: FakePlugin = {
    id: "bad",
    name: "<img src=x onerror=alert(1)>",
    document: { version: 1, settings: many },
    view: { homepage: "javascript:alert(1)", readme: "y".repeat(1_000_000), capabilities: [wide] },
  };
  const BLOCKED: FakePlugin = { id: "blocked", name: "Blocked", document: { version: 1 }, view: { status: "blocklisted", blockReason: "<script>alert(1)</script>" } };

  it("marks only a verified publisher with the app's Verified badge, and an unverified sideload as Unverified, whatever the name says", async () => {
    const posing: FakePlugin = { id: "pose", name: "Poser", document: { version: 1 }, view: { publisher: { name: "Acme · Verified ✓", isVerified: false } } };
    const sideload: FakePlugin = { id: "side", name: "Side", document: { version: 1 }, view: { publisher: { name: "Acme", isVerified: false }, isSideloaded: true } };
    const real: FakePlugin = { id: "real", name: "Real", document: { version: 1 }, view: { publisher: { name: "\u202EAcme", isVerified: true } } };
    await showSection([posing, sideload, real]);
    const rows = [...document.querySelectorAll(".plugin-list-row")];
    const badges = rows.map((row) => [...row.querySelectorAll(".plugin-badge")].map((badge) => badge.textContent));
    expect(badges).toEqual([[], ["Unverified"], ["Verified"]]);
    expect(rows[0]?.querySelector(".plugin-publisher")?.textContent).toBe("Acme · Verified ✓");
    expect(rows[2]?.querySelector(".plugin-publisher")?.textContent).toBe("Acme");
    await openPage("Side");
    expect([...document.querySelectorAll(".plugin-page-header .plugin-badge")].map((badge) => badge.textContent)).toEqual(["Unverified"]);
  });

  it("draws its words as text, bounds them, opens no script link, and shows no oversized form", async () => {
    await showSection([HOSTILE, BLOCKED]);
    expect(document.querySelector("img, script")).toBeNull();
    expect(screen.getByText(wholeText("Removed by Bitwire: <script>alert(1)</script>"))).toBeTruthy();
    expect((screen.getByRole("switch", { name: "Turn on Blocked" }) as HTMLButtonElement).disabled).toBe(true);
    await openPage("<img src=x onerror=alert(1)>");
    expect(screen.queryByRole("button", { name: "Homepage" })).toBeNull();
    expect(screen.getByText(wholeText("<img src=x onerror=alert(1)> sent settings Bitwire can't show."))).toBeTruthy();
    await person().click(screen.getByRole("tab", { name: "Permissions" }));
    expect((screen.getByText(wholeText(/High risk/)).textContent ?? "").length).toBeLessThan(400);
    await person().click(screen.getByRole("tab", { name: "About" }));
    expect((document.querySelector(".plugin-readme")?.textContent ?? "").length).toBeLessThanOrEqual(4_000);
  });
});
