// A hostile plugin's words on every Settings → Plugins surface, as the
// plugin list gives them: a right-to-left override and 100 KB, cleaned and
// cut wherever they are drawn. Each test's order is the gated gateway's
// answers.

import { render, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { toasts } from "../../components";
import { EngineError } from "../../engine/errors";
import { plain } from "../../i18n";
import { answerReads, type FakePlugin, pluginWindow } from "../../testing/pluginWindow";
import { person, settle, settleReads } from "../../testing/user";
import { wholeText } from "../../testing/wholeText";
import { PluginsSection } from "./PluginsSection";

const BIDI = /[\u202A-\u202E\u2066-\u2069]/u;
const NAME = `\u202EBitwire${"n".repeat(100_000)}`;
const SHOWN = `Bitwire${"n".repeat(72)}…`;

const EVIL: FakePlugin = {
  id: "evil",
  name: NAME,
  document: { version: 1, settings: [{ id: "topic", type: "string", label: "Topic" }] },
  view: { license: `\u202EMIT${"L".repeat(10_000)}`, publisher: { name: `\u202E${"p".repeat(1_000)}`, isVerified: false }, capabilities: [{ name: "exec", scope: { programs: ["sh"] }, risk: "high", isOptional: false, state: "revoked" }] },
};

afterEach(() => {
  expect(document.body.textContent ?? "").not.toMatch(BIDI);
  for (const element of document.querySelectorAll("[aria-label]")) {
    expect(element.getAttribute("aria-label") ?? "").not.toMatch(BIDI);
  }
  toasts.items.forEach((toast) => toasts.dismiss(toast.id));
});

async function showPage() {
  const window = pluginWindow();
  render(() => window.wrap(() => <PluginsSection choosePackage={async () => null} />));
  await answerReads(window.plugins, [EVIL]);
  return window;
}

describe("a hostile plugin's words in Settings → Plugins", () => {
  it("are cleaned and cut in the list's name, switch, and publisher, and in a refused switch's toast", async () => {
    const { plugins } = await showPage();
    expect(screen.getByRole("button", { name: SHOWN })).toBeTruthy();
    expect([...(document.querySelector(".plugin-publisher")?.textContent ?? "")]).toHaveLength(80);
    screen.getByRole("switch", { name: `Turn on ${SHOWN}` }).focus();
    await person().keyboard(" ");
    plugins.take("disable").refuse(new EngineError({ code: 1401, message: `\u202Eno${"r".repeat(10_000)}`, data: { kind: "plugin" } }));
    await settleReads();
    const [message] = toasts.items.map((toast) => plain(toast.message));
    expect(message?.startsWith(`Couldn't turn off ${SHOWN}: no`)).toBe(true);
    expect(message ?? "").not.toMatch(BIDI);
  });

  it("are cleaned and cut in the page's heading, tabs, license, and the dialogs it opens", async () => {
    await showPage();
    await person().click(screen.getByRole("button", { name: SHOWN }));
    settle();
    expect(screen.getByRole("heading", { name: SHOWN })).toBeTruthy();
    expect(screen.getByRole("tablist", { name: `${SHOWN} tabs` })).toBeTruthy();
    await person().click(screen.getByRole("tab", { name: "About" }));
    expect([...(screen.getByText(wholeText(/^License: /)).textContent ?? "")]).toHaveLength("License: ".length + 200);
    await person().click(screen.getByRole("tab", { name: "Permissions" }));
    await person().click(screen.getByRole("button", { name: "Allow Run programs" }));
    const question = screen.getByRole("alertdialog");
    expect(question.querySelector(".bw-sheet-source")?.textContent).toBe(`From ${SHOWN}`);
    expect(within(question).getByText(wholeText(`High risk: ${SHOWN} can then run programs on this computer: sh.`))).toBeTruthy();
    await person().keyboard("{Escape}");
    await person().click(screen.getByRole("button", { name: "Uninstall…" }));
    expect(screen.getByRole("alertdialog", { name: `Uninstall ${SHOWN}?` })).toBeTruthy();
  });
});
