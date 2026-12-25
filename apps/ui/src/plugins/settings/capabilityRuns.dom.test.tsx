// #632 (the Architect's ruling on attributes): what a plugin declares inside
// a capability phrase is a value of the app's sentence; a label a component
// draws sits in a run of its own while its aria-label is plain text; and an
// app sentence with a plugin value in an attribute is `sentence()`'s text.

import { cleanup, render, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { Switch, Tabs } from "../../components";
import { sentence, valueRun } from "../../i18n";
import { answerReads, type FakePlugin, pluginWindow } from "../../testing/pluginWindow";
import { person, settle } from "../../testing/user";
import { BoolControl } from "../TextControls";
import type { CapabilityView } from "../wire";
import { HighRiskConsent } from "./CapabilityReview";
import { RegrantQuestion } from "./InfoTabs";
import { PluginsSection } from "./PluginsSection";

afterEach(cleanup);

const MARKS = /[\u200E\u200F\u2066-\u2069]/u;
const ARABIC = "اسم الخادم";
const PROGRAM = "مشغل";
const exec: CapabilityView = { name: "exec", scope: { programs: [PROGRAM] }, risk: "high", isOptional: false, state: "revoked" };

function copiedFrom(element: Element | null): string {
  const selection = window.getSelection();
  selection?.selectAllChildren(element as Element);
  return selection?.toString() ?? "";
}

const runsIn = (element: Element | null) => [...(element?.querySelectorAll("bdi") ?? [])].map((run) => run.textContent);

describe("what a plugin declares inside a capability phrase", () => {
  it("is its own run in the high-risk warning and in the checkbox, and both copy clean", () => {
    render(() => <HighRiskConsent pluginName={ARABIC} capabilities={[exec]} isUnderstood={false} onChange={() => undefined} />);
    const warning = screen.getByRole("status");
    const label = document.querySelector(".bw-checkbox-label");

    expect(runsIn(warning)).toEqual([ARABIC, PROGRAM]);
    expect(copiedFrom(warning)).toBe(`High risk: ${ARABIC} can run programs on this computer: ${PROGRAM}.`);
    expect(runsIn(label)).toEqual([PROGRAM]);
    expect(copiedFrom(label)).toBe(`I understand this plugin can run programs on this computer: ${PROGRAM}`);
    expect(MARKS.test(copiedFrom(warning) + copiedFrom(label))).toBe(false);
  });

  it("is its own run in the title and the warning of the question that allows it again", () => {
    render(() => <RegrantQuestion plugin={{ id: "p", name: ARABIC, version: "1", description: "", status: "enabled", isSideloaded: true, hasUi: false, capabilities: [exec] }} capability={exec} onAllow={() => undefined} onClose={() => undefined} />);
    const dialog = screen.getByRole("alertdialog");
    const title = dialog.querySelector(".bw-sheet-title-text");
    const warning = within(dialog).getByRole("status");

    expect(runsIn(title)).toEqual([ARABIC, PROGRAM]);
    expect(copiedFrom(title)).toBe(`Allow ${ARABIC} to run programs on this computer: ${PROGRAM}?`);
    expect(runsIn(warning)).toEqual([ARABIC, PROGRAM]);
    expect(copiedFrom(warning)).toBe(`High risk: ${ARABIC} can then run programs on this computer: ${PROGRAM}.`);
  });
});

describe("a label a component draws", () => {
  it("is drawn in a run of its own beside a plugin's switch, whose aria-label is the plain text", () => {
    render(() => (
      <BoolControl field={{ id: "b", type: "bool", label: ARABIC, isRequired: false }} value={false} inputId="b" describedBy={undefined} isInvalid={false} isDisabled={false} isSaved={false} isBusy={false} options={undefined} onRetry={() => undefined} onPress={() => undefined} chooseFolder={undefined} onChange={() => undefined} />
    ));

    expect(runsIn(document.body)).toEqual([ARABIC]);
    expect(screen.getByRole("switch").getAttribute("aria-label")).toBe(ARABIC);
    expect(copiedFrom(document.body)).toBe(ARABIC);
  });

  it("takes our sentence for a Switch's name, and speaks it as plain text", () => {
    render(() => <Switch label={sentence("plugins-turn-on-label", { plugin: ARABIC })} isOn={false} onChange={() => undefined} />);

    expect(screen.getByRole("switch").getAttribute("aria-label")).toBe(`Turn on ${ARABIC}`);
  });

  it("is in a run of its own on a Tab, and the tab list's aria-label is the plain text", () => {
    render(() => <Tabs label={sentence("plugins-tabs-label", { plugin: ARABIC })} value="a" onChange={() => undefined} tabs={[{ value: "a", label: valueRun(ARABIC), content: () => null }]} />);

    expect(runsIn(screen.getByRole("tab"))).toEqual([ARABIC]);
    expect(screen.getByRole("tablist").getAttribute("aria-label")).toBe(`${ARABIC} tabs`);
    expect(MARKS.test(screen.getByRole("tablist").getAttribute("aria-label") ?? "")).toBe(false);
  });
});

describe("an app sentence with a plugin value in an attribute", () => {
  it("is sentence()'s text, with no mark, on a plugin's switch", async () => {
    const plugin: FakePlugin = { id: "p", name: ARABIC, document: { version: 1 }, view: {} };
    const window = pluginWindow();
    render(() => window.wrap(() => <PluginsSection choosePackage={async () => null} />));
    await answerReads(window.plugins, [plugin]);
    await person().tab();
    settle();
    const label = screen.getByRole("switch").getAttribute("aria-label");

    expect(label).toBe(sentence("plugins-turn-on-label", { plugin: ARABIC }).text);
    expect(label).toBe(`Turn on ${ARABIC}`);
    expect(MARKS.test(label ?? "")).toBe(false);
  });
});
