import { render, screen } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { startLocale } from "../i18n";
import type { Shell } from "../shell";
import { SCENARIOS } from "../preview/scenario";
import { settleReads } from "../testing/user";
import type { UpdateStatus } from "../update/status";
import { type FailedConnection, StartFailed } from "./StartFailed";

const shellFinding = (status: UpdateStatus) =>
  ({
    updateStatus: () => Promise.resolve(status),
    onUpdateStatus: () => () => undefined,
  }) as unknown as Shell;

function failureIn(name: "start-failed" | "start-failed-config" | "start-failed-newer" | "start-failed-policy" | "start-failed-foreign-link" | "start-failed-client-file"): FailedConnection {
  const connection = SCENARIOS[name].connection;
  if (connection.kind !== "refused") {
    throw new Error(`${name} refuses the start`);
  }
  return { kind: "failed", cause: connection.cause, reason: "reason" in connection ? connection.reason : undefined };
}

function textOutsideValues(root: Element): string[] {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const texts: string[] = [];
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    const isValue = node.parentElement?.closest(".bw-value, bdi") !== null;
    const text = node.textContent?.trim() ?? "";
    if (!isValue && text !== "") texts.push(text);
  }
  return texts;
}

afterEach(() => startLocale({ locale: "en-US", region: "en-US" }, document.documentElement));

describe("the Start failed screen", () => {
  it("tells a policy failure to the administrator, with a restart and no default-settings action", () => {
    render(() => <StartFailed failure={failureIn("start-failed-policy")} shell={shellFinding({ kind: "idle" })} onRestart={() => undefined} />);

    expect(screen.getByRole("alert").textContent).toContain("Your organization's policy for Bitwire can't be applied: /etc/bitwire/policy.toml: connections.per_job must be 1 to 32. Contact your administrator.");
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual(["Restart engine"]);
  });

  it("names a link of another user's above the data folder beside the folder, both in full, with the usual actions", () => {
    render(() => <StartFailed failure={failureIn("start-failed-foreign-link")} shell={shellFinding({ kind: "idle" })} onRestart={() => undefined} />);

    expect(screen.getByRole("alert").querySelector(".bw-value")?.textContent).toBe(
      "Bitwire can't use its data folder, /Users/preview/Library/Application Support/Bitwire, because /Users/preview/Library, on the way to it, is a link another user of this computer controls. Choose a folder inside your home folder, or have that link removed.",
    );
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual(["Restart engine"]);
  });

  it("offers Restart engine for a file the engine left that the window refused while it runs (T1336, #565)", () => {
    render(() => <StartFailed failure={failureIn("start-failed-client-file")} shell={shellFinding({ kind: "idle" })} onRestart={() => undefined} />);

    expect(screen.getByRole("alert").querySelector(".bw-value")?.textContent).toBe(
      "Bitwire didn't start because it couldn't make its data folder, /Users/preview/Library/Application Support/Bitwire, private to your account: its rpc.token is refused: it is not a regular file.",
    );
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual(["Restart engine"]);
  });

  it.each(["start-failed", "start-failed-config", "start-failed-newer", "start-failed-policy", "start-failed-foreign-link"] as const)("takes every word but the engine's cause from the catalogue in %s", async (name) => {
    startLocale({ locale: "en-XA", region: "en-US" }, document.documentElement);
    render(() => <StartFailed failure={failureIn(name)} shell={shellFinding({ kind: "ready", version: "1.1.0", notes: null, releaseUrl: "https://github.com/carlelieser/bitwire/releases/tag/v1.1.0" })} onRestart={() => undefined} />);
    await settleReads();

    const texts = textOutsideValues(screen.getByRole("alert"));
    expect(texts.length).toBeGreaterThanOrEqual(2);
    // A value in a sentence splits the sentence's text around its own element, so a piece may hold only the opening or the closing bracket.
    expect(texts.filter((text) => !text.startsWith("⟦") && !text.endsWith("⟧"))).toEqual([]);
    expect(screen.getByRole("alert").querySelector(".bw-value")?.textContent).toBe(failureIn(name).cause);
  });

  it("shows why the update check came to nothing as a value, its own words", async () => {
    const cause = "The update server answered 503.";
    startLocale({ locale: "en-XA", region: "en-US" }, document.documentElement);
    render(() => <StartFailed failure={failureIn("start-failed-newer")} shell={shellFinding({ kind: "failed", cause })} onRestart={() => undefined} />);
    await settleReads();

    expect(textOutsideValues(screen.getByRole("alert")).filter((text) => !/^⟦[^]*⟧$/.test(text))).toEqual([]);
    expect([...screen.getByRole("alert").querySelectorAll(".bw-value")].map((value) => value.textContent)).toEqual([failureIn("start-failed-newer").cause, cause]);
  });
});
