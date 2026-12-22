import { screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { engine, SAVED, tabbed } from "../testing/requestPane";
import { person, settleReads } from "../testing/user";
import { RETRY_FIRST_MS } from "./retry";

describe("request tab's Retry", () => {
  /** A request tab in the tabs of the detail pane, failing on the keychain until `recover`. */
  async function failing(detail: "credentials_unavailable" | "credentials_unreadable") {
    const user = person();
    const fake = engine({ j1: SAVED });
    fake.keychain.failure = detail;
    tabbed(fake.api);
    await user.click(screen.getByRole("tab", { name: "Request" }));
    await settleReads();
    const retry = screen.getByRole("button", { name: "Retry" });
    return { user, fake, retry };
  }

  it("says it is working while its read is in flight, takes no second press, and moves the focus to the panel when it answers", async () => {
    const { user, fake, retry } = await failing("credentials_unreadable");
    delete fake.keychain.failure;
    fake.keychain.isHeld = true;
    retry.focus();

    await user.keyboard("{Enter}");
    expect(retry.getAttribute("aria-busy")).toBe("true");
    await user.keyboard("{Enter}");
    expect(fake.reads).toHaveLength(2);
    expect(document.activeElement).toBe(retry);

    await fake.release();

    expect(screen.queryByRole("alert")).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("tabpanel").firstElementChild);
  });

  it("keeps the focus on Retry, and announces the failure again, when the read fails again", async () => {
    const { user, fake, retry } = await failing("credentials_unreadable");
    const message = () => screen.getByRole("alert").querySelector(".bw-inline-alert-message")?.firstElementChild as Element;
    const before = message();
    fake.keychain.isHeld = true;
    retry.focus();

    await user.keyboard("{Enter}");
    await fake.release();

    expect(screen.getByRole("button", { name: "Retry" })).toBe(retry);
    expect(retry.getAttribute("aria-busy")).not.toBe("true");
    expect(document.activeElement).toBe(retry);
    expect(message()).not.toBe(before);
    expect(message().textContent).toBe(before.textContent);
  });

  it("does not announce again a failure it tried again on its own", async () => {
    const { fake } = await failing("credentials_unavailable");
    const alert = () => screen.getByRole("alert").querySelector(".bw-inline-alert-message")?.firstElementChild;
    const before = alert();

    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS);

    expect(fake.reads).toHaveLength(2);
    expect(alert()).toBe(before);
  });
});
