// The main window's plugin surfaces by pointer and keyboard: the context
// menu's group, the palette's Plugin actions, the detail pane's pause and
// panels, and the sheets the actions open. Each test's order is the gated
// gateway's answers; nothing changes without plugins.

import { render, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { toasts } from "../components";
import { Overview } from "../detail/Overview";
import type { JobView } from "../engine/rpc.gen";
import { JobMenu, notForEvery } from "../jobs/JobMenu";
import { type ContextDeps, createPaletteContext } from "../palette/context";
import { PaletteHost } from "../palette/PaletteHost";
import { DEFAULTS } from "../settings/client";
import { job } from "../sidebar/fixtures";
import { answerReads, type FakePlugin, pluginWindow } from "../testing/pluginWindow";
import { recordingEngine, rowOf } from "../testing/signIn";
import { person, settle, settleReads } from "../testing/user";
import { PluginsProvider } from "./context";

const ANCHOR = { x: 10, y: 10, width: 0, height: 0 };

const GITHUB: FakePlugin = {
  id: "gh",
  name: "GitHub Releases",
  document: {
    version: 1,
    contextActions: [{ id: "copy-sums", label: "Copy checksums", when: "job.ext == 'iso'" }],
    globalActions: [{ id: "check", label: "Check for new releases" }],
    jobPanels: [{ id: "release", label: "Release", fields: [{ label: "Tag", metaKey: "release" }, { label: "Page", metaKey: "page", format: "url" }, { label: "Script", metaKey: "script", format: "url" }] }],
  },
};

const HOSTILE: FakePlugin = {
  id: "bad",
  name: "<b>Bad</b>",
  document: { version: 1, contextActions: [{ id: "x", label: "<img src=x onerror=alert(1)>Run" }], globalActions: [{ id: "y", label: "<script>alert(1)</script>" }] },
};

const FLOOD: FakePlugin = { id: "flood", name: "Flood", document: { version: 1, contextActions: Array.from({ length: 10_000 }, (_, index) => ({ id: `a${index}`, label: "A" })) } };

const iso = job("j1", { name: "disk.iso", state: "complete", completedBytes: 1, totalBytes: 1 });

afterEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

function menuItems(): string[] {
  return screen.getAllByRole("menuitem").map((item) => item.textContent ?? "");
}

/** Every row given at once, as when the list holds them all. */
const held = (rows: ReturnType<typeof rowOf>[]) => (run: (rows: readonly ReturnType<typeof rowOf>[]) => void) => run(rows);

/** The menu over `jobs`, the rows the list holds; `selected` are every selected job's rows, read by id where the list holds none. */
async function openMenu(list: FakePlugin[], jobs: JobView[] = [iso], selected: JobView[] = jobs) {
  const window = pluginWindow();
  render(() => window.wrap(() => <JobMenu rows={jobs.map(rowOf)} withSelected={held(selected.map(rowOf))} queues={[]} isDimmed={false} anchor={ANCHOR} onAction={() => undefined} onClose={() => undefined} />));
  await answerReads(window.plugins, list);
  settle();
  return window;
}

describe("the job context menu", () => {
  it("lists the same items without plugins as with an engine that has none", () => {
    render(() => <JobMenu rows={[rowOf(iso)]} withSelected={held([rowOf(iso)])} queues={[]} isDimmed={false} anchor={ANCHOR} onAction={() => undefined} onClose={() => undefined} />);
    settle();
    const alone = menuItems();
    document.body.innerHTML = "";
    render(() => (
      <PluginsProvider>
        <JobMenu rows={[rowOf(iso)]} withSelected={held([rowOf(iso)])} queues={[]} isDimmed={false} anchor={ANCHOR} onAction={() => undefined} onClose={() => undefined} />
      </PluginsProvider>
    ));
    settle();
    expect(menuItems()).toEqual(alone);
  });

  it("lists a plugin's action before Remove, and runs it for the selected jobs by keyboard", async () => {
    const { plugins } = await openMenu([GITHUB]);
    expect(menuItems().slice(-2)).toEqual(["Copy checksums", "Remove…"]);
    screen.getByRole("menuitem", { name: "Copy checksums" }).focus();
    await person().keyboard("{Enter}");
    expect(plugins.take("invoke").params).toEqual([{ id: "gh", actionId: "copy-sums", jobIds: ["j1"], values: {} }]);
  });

  it("leaves out an action whose predicate fails for any one of the selected jobs", async () => {
    const zip = job("j2", { name: "files.zip", state: "complete", completedBytes: 1, totalBytes: 1 });
    await openMenu([GITHUB], [iso, zip]);
    expect(menuItems()).not.toContain("Copy checksums");
  });

  it("runs an action on every selected job, though the list holds the row of only one", async () => {
    const more = [2, 3].map((index) => job(`j${index}`, { name: `disk${index}.iso`, state: "complete", completedBytes: 1, totalBytes: 1 }));
    const { plugins } = await openMenu([GITHUB], [iso], [iso, ...more]);

    await person().click(screen.getByRole("menuitem", { name: "Copy checksums" }));

    expect(plugins.take("invoke").params).toEqual([{ id: "gh", actionId: "copy-sums", jobIds: ["j1", "j2", "j3"], values: {} }]);
  });

  it("runs nothing when a selected job the list does not hold fails the action's predicate, and says so once", async () => {
    const zip = job("j2", { name: "files.zip", state: "complete", completedBytes: 1, totalBytes: 1 });
    const { plugins } = await openMenu([GITHUB], [iso], [iso, zip]);

    await person().click(screen.getByRole("menuitem", { name: "Copy checksums" }));

    expect(plugins.waiting("invoke")).toHaveLength(0);
    expect(toasts.items.map((toast) => toast.message)).toEqual([notForEvery("Copy checksums")]);
  });

  it("draws markup in labels as text, and leaves out a description with 10,000 actions", async () => {
    const { plugins } = await openMenu([HOSTILE, FLOOD]);
    const item = screen.getByRole("menuitem", { name: "<img src=x onerror=alert(1)>Run" });
    expect(item.querySelector("img")).toBeNull();
    expect(menuItems().filter((label) => label === "A")).toEqual([]);
    await person().click(item);
    expect(plugins.waiting("invoke")).toHaveLength(1);
  });
});

function paletteDeps(): ContextDeps {
  const none = () => undefined;
  return {
    api: {} as never,
    shell: {} as never,
    window: {} as never,
    data: { table: { jobs: () => [] }, counts: () => null, queueNames: () => new Map(), categoryLabels: () => new Map() } as never,
    chosen: { selected: () => [] } as never,
    isDimmed: () => false,
    isMac: true,
    client: { settings: () => DEFAULTS, patch: none },
    limit: { current: () => null, presets: () => [] },
  };
}

function Palette() {
  return <PaletteHost context={createPaletteContext(paletteDeps())} />;
}

describe("the command palette", () => {
  it("has no Plugin actions without plugins", async () => {
    render(() => <Palette />);
    await person().keyboard("{Meta>}k{/Meta}");
    expect(screen.queryByText("Plugin actions")).toBeNull();
  });

  it("lists each global action prefixed by its plugin, as text, and runs it", async () => {
    const window = pluginWindow();
    render(() => window.wrap(() => <Palette />));
    await answerReads(window.plugins, [GITHUB, HOSTILE]);
    const user = person();
    await user.keyboard("{Meta>}k{/Meta}");
    await user.keyboard("releases");
    const option = screen.getByRole("option", { name: /GitHub Releases: Check for new releases/ });
    await user.keyboard("{Enter}");
    expect(option).toBeTruthy();
    expect(window.plugins.take("invoke").params).toEqual([{ id: "gh", actionId: "check", jobIds: [], values: {} }]);
    await user.keyboard("{Meta>}k{/Meta}");
    await user.keyboard("script");
    expect(screen.getByRole("option", { name: /<b>Bad<\/b>: <script>alert\(1\)<\/script>/ }).querySelector("script, b")).toBeNull();
  });
});

function showOverview(entry: JobView, window = pluginWindow()) {
  render(() => window.wrap(() => <Overview api={recordingEngine().api} row={rowOf(entry)} detail={undefined} queueName={undefined} sizeBase={1000} isDisabled={false} onCommand={() => undefined} />));
  return window;
}

const QUESTION = { title: "Choose a mirror", submit: "Use this mirror", fields: [{ id: "mirror", type: "select", label: "Mirror", required: true, options: [{ value: "fra", label: "Frankfurt" }] }] };

describe("the detail pane", () => {
  it("keeps its own words for a plugin's pause without plugins", () => {
    render(() => <Overview api={recordingEngine().api} row={rowOf(job("j1", { state: "paused", pausedReason: "input_required" }))} detail={undefined} queueName={undefined} sizeBase={1000} isDisabled={false} onCommand={() => undefined} />);
    expect(screen.getByText("The download needs more information.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Answer…" })).toBeNull();
  });

  it("asks a plugin's question in a sheet and sends the answer with job.answer", async () => {
    const window = pluginWindow();
    window.plugins.fields = () => ({ plugin: { id: "m", name: "Mirror Finder" }, inputForm: QUESTION });
    showOverview(job("j1", { state: "paused", pausedReason: "input_required" }), window);
    await answerReads(window.plugins, []);
    expect(screen.getByText("Mirror Finder needs more information.")).toBeTruthy();
    const user = person();
    await user.click(screen.getByRole("button", { name: "Answer…" }));
    settle();
    await user.click(screen.getByRole("button", { name: "Use this mirror" }));
    expect(window.plugins.waiting("answer")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: /Mirror/ }));
    await user.click(await screen.findByRole("option", { name: "Frankfurt" }));
    await user.click(screen.getByRole("button", { name: "Use this mirror" }));
    const answer = window.plugins.take("answer");
    expect(answer.params).toEqual(["j1", { mirror: "fra" }]);
    answer.answer();
    await settleReads();
    expect(screen.queryByRole("button", { name: "Use this mirror" })).toBeNull();
  });

  it("turns on the plugin a pause names, by keyboard", async () => {
    const window = pluginWindow();
    window.plugins.fields = () => ({ plugin: { id: "media", name: "Media Info" } });
    showOverview(job("j1", { state: "paused", pausedReason: "adapter_disabled" }), window);
    await answerReads(window.plugins, []);
    screen.getByRole("button", { name: "Turn on Media Info" }).focus();
    await person().keyboard("{Enter}");
    expect(window.plugins.take("enable").params).toEqual(["media"]);
  });

  it("shows a plugin's panel, opening only a web link", async () => {
    const window = pluginWindow();
    window.plugins.fields = () => ({ pluginMeta: { gh: { release: "v2.3.0", page: "https://github.com/bitwire", script: "javascript:alert(1)" } } });
    showOverview(iso, window);
    await answerReads(window.plugins, [GITHUB]);
    const panel = screen.getByRole("region", { name: "Release, from GitHub Releases" });
    expect(within(panel).getByText("v2.3.0")).toBeTruthy();
    expect(within(panel).getAllByRole("button", { name: "Open" })).toHaveLength(1);
    await person().click(within(panel).getByRole("button", { name: "Open" }));
    expect(window.opened).toEqual([]);
    await person().click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Open" }));
    expect(window.opened).toEqual(["https://github.com/bitwire"]);
    expect(within(panel).getByText("javascript:alert(1)")).toBeTruthy();
  });
});

describe("the sheets plugin actions open", () => {
  it("names where a panel's link goes before it opens, and opens nothing on Cancel or Escape", async () => {
    const window = pluginWindow();
    window.plugins.fields = () => ({ pluginMeta: { gh: { page: "https://bücher.example:8443/notes" } } });
    showOverview(iso, window);
    await answerReads(window.plugins, [GITHUB]);
    await person().click(screen.getByRole("button", { name: "Open" }));
    const question = screen.getByRole("alertdialog", { name: "From GitHub Releases Open a link from GitHub Releases?" });
    expect(within(question).getByText("GitHub Releases wants to open xn--bcher-kva.example:8443 in your browser.")).toBeTruthy();
    expect(document.activeElement?.textContent).toBe("Cancel");
    await person().keyboard("{Enter}");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await person().click(screen.getByRole("button", { name: "Open" }));
    await person().keyboard("{Escape}");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(window.opened).toEqual([]);
  });

  it("opens a panel's link by keyboard once Open, the primary button, is chosen", async () => {
    const window = pluginWindow();
    window.plugins.fields = () => ({ pluginMeta: { gh: { page: "https://github.com/bitwire" } } });
    showOverview(iso, window);
    await answerReads(window.plugins, [GITHUB]);
    await person().click(screen.getByRole("button", { name: "Open" }));
    const open = within(screen.getByRole("alertdialog")).getByRole("button", { name: "Open" });
    expect(open.getAttribute("data-variant")).toBe("primary");
    await person().tab();
    expect(document.activeElement).toBe(open);
    await person().keyboard("{Enter}");
    expect(window.opened).toEqual(["https://github.com/bitwire"]);
  });

  it("waits for a sign-in in a sheet, which closes when the engine says it is done", async () => {
    const window = pluginWindow();
    render(() => window.wrap(() => <Palette />));
    await answerReads(window.plugins, [GITHUB]);
    await person().keyboard("{Meta>}k{/Meta}");
    await person().keyboard("releases{Enter}");
    window.plugins.take("invoke").answer({ effects: [{ kind: "beginSignIn", signInId: "s1", url: "https://github.com/login" }] });
    await settleReads();
    expect(window.opened).toEqual([]);
    await person().click(screen.getByRole("button", { name: "Open" }));
    expect(screen.getByText("Finish signing in to GitHub Releases in your browser.")).toBeTruthy();
    expect(window.opened).toEqual(["https://github.com/login"]);
    window.plugins.emit({ seq: 1, id: "gh", change: "signIn", signIn: { signInId: "s1", outcome: "done", effects: [{ kind: "showToast", message: "Signed in as ada." }] } });
    await settleReads();
    expect(screen.queryByText("Finish signing in to GitHub Releases in your browser.")).toBeNull();
    expect(toasts.items.map((toast) => toast.message)).toContain("Signed in as ada.");
  });
});
