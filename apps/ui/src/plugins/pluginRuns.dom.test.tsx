// #632 item 3: text a plugin supplies is untrusted display text. Standing
// alone it is set in a direction run of its own; inside one of the app's
// sentences it is a value of that sentence. Either way copying it gives the
// text and none of the app's marks, and no direction control the plugin
// wrote reaches the page.

import { cleanup, render } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { Prose } from "../components";
import type { Words } from "../i18n";
import { open, sheet } from "../testing/pluginFormSheet";
import { settle } from "../testing/user";
import { performAll } from "./perform";
import { cleanPluginView } from "./pluginText";

afterEach(cleanup);

const MARKS = /[\u200E\u200F\u2066-\u2069]/u;
const BIDI = /[\u202A-\u202E\u2066-\u2069]/u;
const ARABIC = "اسم الخادم";

/** What a person gets by selecting everything in `element` and copying. */
function copiedFrom(element: Element | null): string {
  if (element === null) {
    throw new Error("The element is not on the page.");
  }
  const selection = window.getSelection();
  selection?.selectAllChildren(element);
  return selection?.toString() ?? "";
}

const runsIn = (element: Element | null) => [...(element?.querySelectorAll("bdi") ?? [])].map((run) => run.textContent);

describe("a plugin's text standing alone", () => {
  it("sets a field's label in its own run, and copies as the plugin wrote it", () => {
    open({ title: "T", submit: "Go", fields: [{ id: "n", type: "string", label: ARABIC }] });
    const label = sheet().querySelector("label");

    expect(runsIn(label)).toEqual([ARABIC]);
    expect(copiedFrom(label)).toBe(ARABIC);
  });

  it("sets a field's description, a form's message and its title each in a run of their own", () => {
    open({ title: `${ARABIC} عنوان`, message: `${ARABIC} رسالة`, submit: "Go", fields: [{ id: "n", type: "string", label: "Name", description: `${ARABIC} وصف` }] });

    expect(runsIn(sheet().querySelector(".plugin-hint"))).toEqual([`${ARABIC} وصف`]);
    expect(runsIn(sheet().querySelector(".plugin-message"))).toEqual([`${ARABIC} رسالة`]);
    expect(runsIn(sheet().querySelector(".bw-sheet-title-text"))).toEqual([`${ARABIC} عنوان`]);
    expect(copiedFrom(sheet().querySelector(".plugin-hint"))).toBe(`${ARABIC} وصف`);
  });

  it("shows a label that carries an override without it, in a run of its own", () => {
    open({ title: "T", submit: "Go", fields: [{ id: "n", type: "string", label: `\u202E${ARABIC}\u2066` }] });
    const label = sheet().querySelector("label");

    expect(BIDI.test(sheet().textContent ?? "")).toBe(false);
    expect(runsIn(label)).toEqual([ARABIC]);
  });
});

describe("a plugin's name inside the app's sentence", () => {
  it("is a value of the sentence: its own run, and the sentence copies with no mark", () => {
    const { session } = open({ title: "T", submit: "Go", fields: [] }, ARABIC);
    session.pluginChanged("disabled");
    settle();
    const alert = sheet().querySelector(".bw-inline-alert-message");

    expect(runsIn(alert)).toEqual([ARABIC]);
    expect(copiedFrom(alert)).toBe(`${ARABIC} was turned off, so this form can't be sent.`);
    expect(MARKS.test(copiedFrom(alert))).toBe(false);
  });

  it("is the value of the app's From line", () => {
    open({ title: "T", submit: "Go", fields: [] }, ARABIC);
    const source = sheet().querySelector(".bw-sheet-source");

    expect(runsIn(source)).toEqual([ARABIC]);
    expect(copiedFrom(source)).toBe(`From ${ARABIC}`);
  });

  it("shows a name that carries an override without it, in a run of its own", () => {
    const { name } = cleanPluginView({ id: "h", name: `\u202E${ARABIC}\u2066`, version: "1", description: "", status: "enabled", isSideloaded: true, hasUi: true, capabilities: [] });
    const { session } = open({ title: "T", submit: "Go", fields: [] }, name);
    session.pluginChanged("uninstalled");
    settle();

    expect(BIDI.test(sheet().textContent ?? "")).toBe(false);
    expect(runsIn(sheet().querySelector(".bw-inline-alert-message"))).toEqual([ARABIC]);
  });

  it("is a value of a toast the app shows of an effect the plugin sent", async () => {
    const shown: Words[] = [];
    const ports = { toast: (message: Words) => void shown.push(message), copy: () => Promise.resolve(), openUrl: () => Promise.resolve(), revealJob: () => undefined, showForm: () => undefined, beginSignIn: () => undefined, refresh: () => undefined };

    await performAll([{ kind: "refused", what: "showForm" }], ports as never, { pluginName: ARABIC, actionId: "a" });
    const { container } = render(() => <Prose text={shown[0] ?? ""} />);

    expect(runsIn(container)).toEqual([ARABIC]);
    expect(container.textContent).toBe(`${ARABIC} sent a form Bitwire can't show.`);
  });
});
