import { render, screen } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { startLocale } from "../i18n";
import { SCENARIOS } from "../preview/scenario";
import type { Shell } from "../shell";
import { settleReads } from "../testing/user";
import { failureOf } from "./connection";
import { type FailedConnection, StartFailed } from "./StartFailed";

const SENTENCE = "Bitwire's engine stopped soon after it started, three times in a row, so Bitwire has stopped restarting it.";
const CRASH_REPORT = "A crash report was saved on this computer.";

const shell = {
  updateStatus: () => Promise.resolve({ kind: "idle" }),
  onUpdateStatus: () => () => undefined,
} as unknown as Shell;

type Name = "start-failed-keeps-stopping" | "start-failed-keeps-stopping-exit" | "start-failed-keeps-stopping-unknown";

/** The scenario's Start failed, as a window takes it from the shell's answer to joining. */
function failureIn(name: Name): FailedConnection {
  const connection = SCENARIOS[name].connection;
  if (connection.kind !== "refused") {
    throw new Error(`${name} refuses the start`);
  }
  return { kind: "failed", ...failureOf({ ...connection, kind: "failed", generation: 3 }) };
}

function paragraphs(): string[] {
  return [...screen.getByRole("alert").querySelectorAll("p")].map((paragraph) => paragraph.textContent ?? "");
}

afterEach(() => startLocale({ locale: "en-US", region: "en-US" }, document.documentElement));

describe("the Start failed screen when the engine keeps stopping", () => {
  it("says the engine stopped three times, that a crash report was saved, and the signal of the last stop, with the usual actions", () => {
    render(() => <StartFailed failure={failureIn("start-failed-keeps-stopping")} shell={shell} onRestart={() => undefined} />);

    expect(paragraphs()).toEqual([`${SENTENCE} ${CRASH_REPORT}`, "Last stop: signal SIGSEGV"]);
    expect(screen.getByRole("alert").querySelector("bdi")?.textContent).toBe("SIGSEGV");
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual(["Restart engine"]);
  });

  it("gives the exit code of the last stop and no crash report sentence when none was saved", () => {
    render(() => <StartFailed failure={failureIn("start-failed-keeps-stopping-exit")} shell={shell} onRestart={() => undefined} />);

    expect(paragraphs()).toEqual([SENTENCE, "Last stop: exit code 101"]);
  });

  it("leaves the detail line out when the shell could not tell how the engine ended", () => {
    render(() => <StartFailed failure={failureIn("start-failed-keeps-stopping-unknown")} shell={shell} onRestart={() => undefined} />);

    expect(paragraphs()).toEqual([SENTENCE]);
  });

  it("takes every word from the catalogue", async () => {
    startLocale({ locale: "en-XA", region: "en-US" }, document.documentElement);
    render(() => <StartFailed failure={failureIn("start-failed-keeps-stopping")} shell={shell} onRestart={() => undefined} />);
    await settleReads();

    const texts = paragraphs();
    expect(texts).toHaveLength(2);
    expect(texts.filter((text) => !/^⟦[^]*⟧$/.test(text))).toEqual([]);
  });
});
