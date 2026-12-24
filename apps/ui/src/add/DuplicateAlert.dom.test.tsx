import { render, screen } from "@solidjs/testing-library";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import { fakeApi, type Intercept } from "../request/fakeApi";
import { settleReads } from "../testing/user";
import { AddDialog, DUPLICATE_CHECK_REFUSED } from "./AddDialog";

const LINK = "https://files.example/a.iso";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

async function open(intercept: Intercept) {
  const { api, transport, calls } = await fakeApi("request-options", intercept);
  render(() => <AddDialog api={api} transport={transport} isStandalone={false} initial={LINK} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />);
  await settleReads();
  return calls;
}

const refuseCheck: Intercept = (method) => (method === "job.checkDuplicates" ? new EngineError({ code: -32603, message: "no", data: { kind: "internal" } }) : undefined);

describe("the add dialog when the duplicate check is refused", () => {
  it("says so in an info alert and keeps Download enabled", async () => {
    await open(refuseCheck);

    const alert = screen.getByText(DUPLICATE_CHECK_REFUSED);
    expect(alert.closest("[role=status]")).not.toBeNull();
    expect((screen.getByRole("button", { name: "Download" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("says nothing when the check answers", async () => {
    await open(() => undefined);

    expect(screen.queryByText(DUPLICATE_CHECK_REFUSED)).toBeNull();
  });

  it("takes the alert away when a retry answers", async () => {
    let isRefusing = true;
    await open((method) => (isRefusing ? refuseCheck(method, undefined) : undefined));

    isRefusing = false;
    await vi.advanceTimersByTimeAsync(1000);

    expect(screen.queryByText(DUPLICATE_CHECK_REFUSED)).toBeNull();
  });
});
