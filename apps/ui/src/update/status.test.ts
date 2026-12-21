import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { canCheck, createUpdates, resultText, type UpdateStatus } from "./status";

function shell(first: UpdateStatus, refusal?: string) {
  let tell: (status: UpdateStatus) => void = () => undefined;
  const answer = () => (refusal === undefined ? Promise.resolve() : Promise.reject(new Error(refusal)));
  return {
    tell: (status: UpdateStatus) => tell(status),
    updateStatus: () => Promise.resolve(first),
    onUpdateStatus: (listener: typeof tell) => ((tell = listener), () => undefined),
    checkForUpdate: answer,
    installUpdate: answer,
  };
}

const settled = () => new Promise((resolve) => setTimeout(resolve));

describe("updates", () => {
  it("shows what an earlier check left, then follows the shell", async () => {
    const subject = shell({ kind: "ready", version: "1.1.0" });
    const updates = createRoot(() => createUpdates(subject));

    await settled();
    expect(updates.status()).toEqual({ kind: "ready", version: "1.1.0" });
    subject.tell({ kind: "failed", cause: "No network." });
    expect(updates.problem()).toBe("No network.");
    subject.tell({ kind: "upToDate" });
    expect(updates.problem()).toBeUndefined();
  });

  it("keeps news that overtook the first answer", async () => {
    const subject = shell({ kind: "idle" });
    const updates = createRoot(() => createUpdates(subject));

    subject.tell({ kind: "checking" });
    await settled();

    expect(updates.status()).toEqual({ kind: "checking" });
  });

  it("says why an install did not happen", async () => {
    const updates = createRoot(() => createUpdates(shell({ kind: "ready", version: "1.1.0" }, "The engine didn't stop in time.")));

    await updates.install();

    expect(updates.problem()).toBe("The engine didn't stop in time.");
  });

  it("offers a check only when none runs and nothing waits", () => {
    expect(canCheck({ kind: "idle" })).toBe(true);
    expect(canCheck({ kind: "failed", cause: "No network." })).toBe(true);
    expect(canCheck({ kind: "checking" })).toBe(false);
    expect(canCheck({ kind: "unavailable" })).toBe(false);
  });

  it("tells the download's percentage once the size is known", () => {
    const downloading = (received: number, total: number | null): UpdateStatus => ({ kind: "downloading", version: "1.1.0", received, total });

    expect(resultText(downloading(0, null))).toBe("Downloading Bitwire 1.1.0…");
    expect(resultText(downloading(5_000, null))).toBe("Downloading Bitwire 1.1.0…");
    expect(resultText(downloading(0, 2_000))).toBe("Downloading Bitwire 1.1.0… 0%");
    expect(resultText(downloading(999, 2_000))).toBe("Downloading Bitwire 1.1.0… 49%");
    expect(resultText(downloading(2_000, 2_000))).toBe("Downloading Bitwire 1.1.0… 100%");
  });
});
