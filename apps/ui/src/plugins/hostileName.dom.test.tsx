// A hostile plugin's name, as its list entry gives it, on every main-window
// surface: cleaned of bidi controls and cut to a label's length wherever it
// is drawn. Each test's order is the gated gateway's answers.

import { render, screen } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { toasts } from "../components";
import { plain } from "../i18n";
import { Overview } from "../detail/Overview";
import { EngineError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { type ContextDeps, createPaletteContext } from "../palette/context";
import { PaletteHost } from "../palette/PaletteHost";
import { DEFAULTS } from "../settings/client";
import { job } from "../sidebar/fixtures";
import { answerReads, type FakePlugin, pluginWindow } from "../testing/pluginWindow";
import { recordingEngine, rowOf } from "../testing/signIn";
import { person, settleReads } from "../testing/user";

const GITHUB: FakePlugin = {
  id: "gh",
  name: "GitHub Releases",
  document: {
    version: 1,
    globalActions: [{ id: "check", label: "Check for new releases" }],
    jobPanels: [{ id: "release", label: "Release", fields: [{ label: "Tag", metaKey: "release" }, { label: "Page", metaKey: "page", format: "url" }] }],
  },
};

const iso = job("j1", { name: "disk.iso", state: "complete", completedBytes: 1, totalBytes: 1 });

afterEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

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

function showOverview(entry: JobView, window = pluginWindow()) {
  render(() => window.wrap(() => <Overview api={recordingEngine().api} row={rowOf(entry)} detail={undefined} queueName={undefined} onReveal={() => undefined} sizeBase={1000} isDisabled={false} onCommand={() => undefined} />));
  return window;
}

/** A name with a right-to-left override and an isolate, and 100 KB long, as a hostile plugin's list entry gives it. */
const EVIL_NAME = `\u202Eevil\u2066${"n".repeat(100_000)}`;
const SHOWN_NAME = `evil${"n".repeat(75)}…`;
const EVIL: FakePlugin = { ...GITHUB, id: "evil", name: EVIL_NAME };
const BIDI = /[\u202A-\u202E\u2066-\u2069]/u;

describe("a hostile plugin name on every main-window surface", () => {
  afterEach(() => expect(document.body.textContent ?? "").not.toMatch(BIDI));

  it("is cleaned and cut in the palette's labels", async () => {
    const window = pluginWindow();
    render(() => window.wrap(() => <Palette />));
    await answerReads(window.plugins, [EVIL]);
    await person().keyboard("{Meta>}k{/Meta}");
    await person().keyboard("releases");
    expect(screen.getByRole("option", { name: new RegExp(`^${SHOWN_NAME}: Check for new releases`) })).toBeTruthy();
  });

  it("is cleaned and cut in a panel's region name and the link dialog's title and body", async () => {
    const window = pluginWindow();
    window.plugins.fields = () => ({ pluginMeta: { evil: { release: "v1", page: "https://github.com/bitwire" } } });
    showOverview(iso, window);
    await answerReads(window.plugins, [EVIL]);
    expect(screen.getByRole("region", { name: `Release, from ${SHOWN_NAME}` })).toBeTruthy();
    await person().click(screen.getByRole("button", { name: "Open" }));
    const question = screen.getByRole("alertdialog");
    expect(question.querySelector(".bw-sheet-source")?.textContent).toBe(`From ${SHOWN_NAME}`);
    expect(question.getAttribute("aria-label") ?? document.getElementById(question.getAttribute("aria-labelledby") ?? "")?.textContent).toBe(`From ${SHOWN_NAME} Open a link from ${SHOWN_NAME}?`);
    expect((question.textContent ?? "").length).toBeLessThan(600);
  });

  it("is cleaned and cut in a form sheet an action shows, and in the toast of an action that fails", async () => {
    const window = pluginWindow();
    render(() => window.wrap(() => <Palette />));
    await answerReads(window.plugins, [EVIL]);
    await person().keyboard("{Meta>}k{/Meta}");
    await person().keyboard("releases{Enter}");
    window.plugins.take("invoke").answer({ effects: [{ kind: "showForm", form: { title: "Bitwire needs your password", submit: "Continue", fields: [{ id: "p", type: "string", label: "Password" }] } }] });
    await settleReads();
    const sheet = screen.getByRole("alertdialog");
    expect(sheet.querySelector(".bw-sheet-source")?.textContent).toBe(`From ${SHOWN_NAME}`);
    expect(sheet.querySelector(".bw-sheet-title")?.firstElementChild?.className).toBe("bw-sheet-source");
    await person().click(screen.getByRole("button", { name: "Continue" }));
    window.plugins.take("invoke").refuse(new EngineError({ code: 1401, message: `\u202Eno${"r".repeat(10_000)}`, data: { kind: "plugin" } }));
    await settleReads();
    expect(sheet.textContent ?? "").toContain(`${SHOWN_NAME} couldn't do this: no`);
    await person().keyboard("{Escape}");
    await person().keyboard("{Meta>}k{/Meta}");
    await person().keyboard("releases{Enter}");
    window.plugins.take("invoke").refuse(new EngineError({ code: 1401, message: "offline", data: { kind: "plugin" } }));
    await settleReads();
    expect(toasts.items.map((toast) => plain(toast.message))).toContain(`${SHOWN_NAME} couldn't run Check for new releases: offline.`);
  });
});

