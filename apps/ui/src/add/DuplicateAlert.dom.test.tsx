import { render, screen } from "@solidjs/testing-library";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { ScenarioName } from "../preview/scenario";
import { fakeApi } from "../request/fakeApi";
import { isUnavailable, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const LINK = "https://files.example/a.iso";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

async function open(scenario: ScenarioName) {
  const { api, transport, calls } = await fakeApi(scenario);
  render(() => <AddDialog api={api} transport={transport} isStandalone={false} initial={LINK} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />);
  await settleReads();
  const checks = () => calls.filter(([method]) => method === "job.checkDuplicates").length;
  return { checks };
}

const alert = () => screen.queryByText("Bitwire couldn't check these links against your downloads, so one you already have may be added again.");

describe("the add dialog when the duplicate check is refused", () => {
  it("says so in an info alert and keeps Download enabled", async () => {
    const { checks } = await open("duplicate-check-refused-always");

    expect(alert()?.closest("[role=status]")).not.toBeNull();
    expect(isUnavailable(screen.getByRole("button", { name: "Download" }))).toBe(false);
    expect(checks()).toBe(1);
  });

  it("says nothing when the check answers", async () => {
    const { checks } = await open("request-options");

    expect(alert()).toBeNull();
    expect(checks()).toBe(1);
  });

  it("takes the alert away when a retry answers, after the waits of 1 s and 2 s", async () => {
    const { checks } = await open("duplicate-check-refused");

    await vi.advanceTimersByTimeAsync(1000);
    expect(alert()).not.toBeNull();
    expect(checks()).toBe(2);

    await vi.advanceTimersByTimeAsync(2000);
    expect(alert()).toBeNull();
    expect(checks()).toBe(3);
  });

  it("shows no alert, and asks nothing again, when the engine is away", async () => {
    const { checks } = await open("duplicate-check-away");
    await vi.advanceTimersByTimeAsync(60_000);

    expect(alert()).toBeNull();
    expect(checks()).toBe(1);
  });
});
