// **Restart to update** shows only while an update is ready; once an install
// failed or found nothing kept, the status says so and **Check now** takes
// its place (P-147, #459).

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { Shell } from "../shell";
import { CheckNow } from "../settings/UpdateFields";
import type { EngineSettingsStore } from "../settings/engine";
import { settleReads } from "../testing/user";
import { UpdateNotice } from "./UpdateNotice";
import type { UpdateStatus } from "./status";

function shell(first: UpdateStatus) {
  let tell: (status: UpdateStatus) => void = () => undefined;
  const subject = {
    updateStatus: () => Promise.resolve(first),
    onUpdateStatus: (listener: typeof tell) => ((tell = listener), () => undefined),
    checkForUpdate: () => Promise.resolve(),
    installUpdate: () => Promise.resolve(),
  };
  return { shell: subject as unknown as Shell, tell: (status: UpdateStatus) => tell(status) };
}

const READY: UpdateStatus = { kind: "ready", version: "1.1.0" };
const restart = () => screen.queryByRole("button", { name: "Restart to update" });
const checkNow = () => screen.queryByRole("button", { name: "Check now" });

describe("Restart to update", () => {
  it("is in the status bar only while an update is ready", async () => {
    const { shell: subject, tell } = shell(READY);
    render(() => <UpdateNotice shell={subject} />);
    await settleReads();
    expect(restart()).not.toBeNull();

    tell({ kind: "failed", cause: "The update failed: nothing." });
    await settleReads();

    expect(restart()).toBeNull();
  });

  it("is not in the status bar when nothing is ready", async () => {
    for (const status of [{ kind: "idle" }, { kind: "upToDate" }, { kind: "failed", cause: "No network." }] as UpdateStatus[]) {
      const { shell: subject } = shell(status);
      const { unmount } = render(() => <UpdateNotice shell={subject} />);
      await settleReads();
      expect(restart()).toBeNull();
      unmount();
    }
  });

  it("gives way to Check now in Settings when the install failed", async () => {
    const { shell: subject, tell } = shell(READY);
    const engine = { isReady: () => true } as EngineSettingsStore;
    render(() => <CheckNow shell={subject} engine={engine} label="Check for updates" />);
    await settleReads();
    expect([restart() !== null, checkNow() !== null]).toEqual([true, false]);

    tell({ kind: "failed", cause: "The downloaded update was damaged. Check again." });
    await settleReads();

    expect([restart() !== null, checkNow() !== null]).toEqual([false, true]);
    expect(screen.getByText("The downloaded update was damaged. Check again.")).not.toBeNull();
  });

  it("gives way to Check now in Settings when nothing was kept and the status was ready", async () => {
    const { shell: subject, tell } = shell(READY);
    const engine = { isReady: () => true } as EngineSettingsStore;
    render(() => <CheckNow shell={subject} engine={engine} label="Check for updates" />);
    await settleReads();

    tell({ kind: "idle" });
    await settleReads();

    expect([restart() !== null, checkNow() !== null]).toEqual([false, true]);
  });
});
