// Settings sentences with a value put it in its own direction run, and copy
// without marks.

import { cleanup, render, screen, within } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

import { Prose } from "../components";
import { EngineError, LinkError, type Problem, problemText } from "../engine/errors";
import type { EngineApi } from "../engine/rpc.gen";
import type { EngineTransport } from "../engine/transport";
import type { Words } from "../i18n";
import { useBrowserFocus } from "../testing/browserFocus";
import { flush, openSection } from "../testing/settingsSection";
import { runSetupAgain } from "./actions";
import { createDraft } from "./draft";
import { createEngineSettings, describeRefusal } from "./engine";
import { folderWords } from "./folderRefusal";
import { bypassEntries } from "./proxy/check";
import { Row } from "./Row";

useBrowserFocus();
afterEach(cleanup);

const MARKS = /[\u200E\u200F\u2066-\u2069]/u;
const ARABIC = "تقرير";

function copiedFrom(element: Element): string {
  const selection = window.getSelection();
  selection?.selectAllChildren(element);
  return selection?.toString() ?? "";
}

function runsAndCopy(element: Element | null): { runs: string[]; copied: string } {
  if (element === null) {
    throw new Error("The element is not on the page.");
  }
  return { runs: [...element.querySelectorAll("bdi")].map((run) => run.textContent ?? ""), copied: copiedFrom(element) };
}

function inRightToLeft(words: Words | undefined) {
  const { container } = render(() => (
    <p dir="rtl">
      <Prose text={words ?? "nothing"} />
    </p>
  ));
  return runsAndCopy(container.querySelector("p"));
}

const engineRefusal = (message: string) => new EngineError({ code: 1500, message, data: { kind: "storage" } });

describe("a row that cannot tell whether its change was saved", () => {
  it("sets the row's label in its own run", async () => {
    const lost = new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false });
    const api = { settingsPatch: () => Promise.reject(lost) } as unknown as EngineApi;
    const transport = { listen: () => () => undefined } as unknown as EngineTransport;
    const settings = createRoot(() => createEngineSettings(api, transport, () => false));
    const problem = await settings.patch({ "speed.global_limit": 1 } as never);
    render(() => (
      <div dir="rtl">
        <Row label={ARABIC} messageId="row-message" problem={problem}>
          <input aria-describedby="row-message" />
        </Row>
      </div>
    ));

    const shown = runsAndCopy(document.getElementById("row-message"));

    expect(shown.runs).toEqual([ARABIC]);
    expect(shown.copied).toBe(`Bitwire lost its connection to the engine before hearing back, so ${ARABIC} may or may not have been saved. Check it once Bitwire reconnects.`);
    expect(MARKS.test(shown.copied)).toBe(false);
  });
});

describe("a refused change", () => {
  it("sets the engine's reason in its own run, after the setting's label", () => {
    const words = describeRefusal(engineRefusal(`connections.per_job ${ARABIC}`), { "connections.per_job": 13 });

    const shown = inRightToLeft(words);

    expect(shown.runs).toEqual(["Per download", ARABIC]);
    expect(shown.copied).toBe(`Bitwire couldn't save Per download: ${ARABIC}.`);
  });

  it("sets a refused folder's reason in its own run", () => {
    const refused = new EngineError({ code: 1104, message: `storage.default_dir ${ARABIC}`, data: { kind: "invalid_input", field: "storage.default_dir" } });

    const shown = inRightToLeft(folderWords(refused));

    expect(shown.runs).toEqual([ARABIC]);
    expect(shown.copied).toBe(`Bitwire couldn't use that folder: ${ARABIC}.`);
  });

  it("sets the shell's reason for setup that did not open in its own run", async () => {
    const shown = inRightToLeft(await runSetupAgain({ runSetupAgain: () => Promise.reject(new Error(`${ARABIC}.`)) }));

    expect(shown.runs).toEqual([ARABIC]);
    expect(shown.copied).toBe(`Bitwire couldn't open setup: ${ARABIC}.`);
  });
});

describe("a field a newer change replaced", () => {
  it("sets the value in force in its own run", async () => {
    const superseded: Problem = { text: "", isUnknown: false, canRetry: false, isSuperseded: true };
    const draft = createRoot(() => createDraft<string>({ current: () => ARABIC, check: (text) => ({ value: text }), send: () => Promise.resolve(superseded) }));
    await draft.commit("other");
    const problem = draft.problem();

    const shown = inRightToLeft(problem === undefined ? undefined : problemText(problem));

    expect(shown.runs).toEqual([ARABIC]);
    expect(shown.copied).toBe(`This setting was changed elsewhere to ${ARABIC} while you were editing. Press Enter to save yours instead.`);
  });
});

describe("a bypass list with a line that is no host", () => {
  it("sets the line's number in its own run", () => {
    const checked = bypassEntries("a.example\nhttps://b.example");

    const shown = inRightToLeft("problem" in checked ? checked.problem : undefined);

    expect(shown.runs).toEqual(["2"]);
    expect(shown.copied).toBe("Line 2 isn't a host, a *.domain, an address, or an address range.");
  });
});

describe("Restore defaults whose answer never came", () => {
  it("sets the section's label in its own run", async () => {
    const { user, engine } = await openSection("downloads");
    vi.spyOn(engine, "settingsReset").mockRejectedValueOnce(new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false }));
    await user.click(screen.getByRole("button", { name: "Restore defaults" }));
    await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Restore" }));
    await flush();

    const shown = runsAndCopy(within(screen.getByRole("alertdialog")).getByRole("status"));

    expect(shown.runs).toEqual(["Downloads"]);
    expect(MARKS.test(shown.copied)).toBe(false);
  });
});
