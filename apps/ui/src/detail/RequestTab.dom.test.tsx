import { render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { toasts } from "../components/toasts";
import type { JobView } from "../engine/rpc.gen";
import { plain } from "../i18n";
import { job } from "../sidebar/fixtures";
import { engine, OTHER, Pane, paused, rowOf, SAVED, tabbed } from "../testing/requestPane";
import { person, settleReads } from "../testing/user";
import { RETRY_FIRST_MS } from "./retry";

describe("request tab", () => {
  it("reads only while it is the selected tab", async () => {
    const user = person();
    const fake = engine({ j1: SAVED });
    tabbed(fake.api);
    await settleReads();
    expect(fake.reads).toEqual([]);
    expect(screen.queryByText("Link")).toBeNull();

    await user.click(screen.getByRole("tab", { name: "Request" }));
    await settleReads();
    expect(fake.reads).toEqual([{ id: "j1", include: ["request"] }]);
    expect(screen.getByText("Authorization", { exact: false })).toBeTruthy();

    await user.click(screen.getByRole("tab", { name: "Overview" }));
    await vi.advanceTimersByTimeAsync(60_000);
    expect(fake.reads).toHaveLength(1);
    expect(screen.queryByText("Link")).toBeNull();
  });

  it("says it is loading until the first read answers", async () => {
    const fake = engine({ j1: SAVED });
    render(() => <Pane api={fake.api} row={() => rowOf(paused())} />);
    const tab = screen.getByText("Loading the request.").parentElement;
    expect(tab?.getAttribute("aria-busy")).toBe("true");

    await settleReads();

    expect(tab?.getAttribute("aria-busy")).toBe("false");
    expect(screen.queryByText("Loading the request.")).toBeNull();
    expect(screen.getByText("Mozilla/5.0")).toBeTruthy();
  });

  it("lists the saved options by name and never a value", async () => {
    const fake = engine({ j1: SAVED });
    render(() => <Pane api={fake.api} row={() => rowOf(paused())} />);
    await settleReads();

    expect(screen.getByText("1 header saved: Authorization. Its value is not shown.")).toBeTruthy();
    expect(screen.getByText("2 cookies saved: session, theme. Values are not shown.")).toBeTruthy();
    expect(screen.getByText("https://example.com")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /show/i })).toBeNull();
  });

  it("starts over when another job is selected, showing nothing of the first", async () => {
    const fake = engine({ j1: SAVED, j2: OTHER });
    const [row, setRow] = createSignal(rowOf(paused("j1")));
    render(() => <Pane api={fake.api} row={row} />);
    await settleReads();
    expect(screen.getByText("Mozilla/5.0")).toBeTruthy();

    setRow(rowOf(paused("j2")));
    expect(screen.queryByText("Mozilla/5.0")).toBeNull();
    expect(screen.getByText("Loading the request.")).toBeTruthy();
    await settleReads();

    expect(screen.getByText("1 header saved: X-Token. Its value is not shown.")).toBeTruthy();
    expect(screen.queryByText("Mozilla/5.0")).toBeNull();
  });

  it("words a locked keychain and an unreadable key as the editor does", async () => {
    const fake = engine({ j1: SAVED });
    fake.keychain.failure = "credentials_unavailable";
    const [row, setRow] = createSignal(rowOf(paused("j1")));
    render(() => <Pane api={fake.api} row={row} />);
    await settleReads();
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain("Bitwire couldn't read this download's saved options: keychain unavailable");

    fake.keychain.failure = "credentials_unreadable";
    setRow(rowOf(paused("j2")));
    await settleReads();

    expect(screen.getByRole("alert").textContent).toContain("Bitwire couldn't read this download's saved options: saved cookies unreadable");
  });

  it("shows the alert, then the options when a later read answers", async () => {
    const fake = engine({ j1: SAVED });
    fake.keychain.failure = "credentials_unavailable";
    render(() => <Pane api={fake.api} row={() => rowOf(paused())} />);
    await settleReads();
    expect(screen.getByRole("alert")).toBeTruthy();
    expect(screen.queryByText("Loading the request.")).toBeNull();
    expect(screen.queryByText("Mozilla/5.0")).toBeNull();

    delete fake.keychain.failure;
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS);

    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByText("Mozilla/5.0")).toBeTruthy();
  });

  it("tries again from Retry, reached and pressed by the keyboard", async () => {
    const user = person();
    const fake = engine({ j1: SAVED });
    fake.keychain.failure = "credentials_unavailable";
    render(() => <Pane api={fake.api} row={() => rowOf(paused())} />);
    await settleReads();
    delete fake.keychain.failure;

    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Retry" }));
    await user.keyboard("{Enter}");
    await settleReads();

    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByText("Mozilla/5.0")).toBeTruthy();
  });

  it("reaches Copy request and Edit… in turn and presses each from the keyboard", async () => {
    const user = person();
    const fake = engine({ j1: SAVED });
    const onEdit = vi.fn();
    render(() => <Pane api={fake.api} row={() => rowOf(paused())} onEdit={onEdit} />);
    await settleReads();

    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Copy request" }));
    const write = vi.spyOn(navigator.clipboard, "writeText");
    await user.keyboard(" ");
    const copied = String(write.mock.calls[0]?.[0]);
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Edit…" }));
    await user.keyboard("{Enter}");

    expect(copied).toContain("Headers: 1 header saved: Authorization. Its value is not shown.");
    expect(copied).toContain("Cookies: 2 cookies saved: session, theme. Values are not shown.");
    expect(onEdit).toHaveBeenCalledTimes(1);
  });

  it("offers Edit… while the options can't be read", async () => {
    const fake = engine({ j1: SAVED });
    fake.keychain.failure = "credentials_unreadable";
    render(() => <Pane api={fake.api} row={() => rowOf(paused())} />);
    await settleReads();

    expect(screen.getByRole("button", { name: "Edit…" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Copy request" })).toBeNull();
  });

  it("offers no Edit… for a finished download or while the engine is away", async () => {
    const fake = engine({ j1: SAVED });
    const [state, setState] = createSignal<JobView["state"]>("complete");
    const [isConnected, setConnected] = createSignal(true);
    render(() => <Pane api={fake.api} row={() => rowOf(job("j1", { state: state() }))} isConnected={isConnected()} />);
    await settleReads();
    expect(screen.queryByRole("button", { name: "Edit…" })).toBeNull();
    expect(screen.getByRole("button", { name: "Copy request" })).toBeTruthy();

    setState("paused");
    await settleReads();
    expect(screen.getByRole("button", { name: "Edit…" })).toBeTruthy();

    setConnected(false);
    await settleReads();
    expect(screen.queryByRole("button", { name: "Edit…" })).toBeNull();
  });

  it("leaves no empty row of actions when it has none to offer", async () => {
    const fake = engine({ j1: SAVED });
    fake.keychain.failure = "credentials_unreadable";
    render(() => <Pane api={fake.api} row={() => rowOf(job("j1", { state: "complete" }))} />);
    await settleReads();

    expect(screen.getByRole("alert")).toBeTruthy();
    expect(document.querySelector(".request-tab-actions")).toBeNull();
  });

  it("shows no row of the last read, nor Copy request, beside the alert of a read that failed", async () => {
    const fake = engine({ j1: SAVED });
    const [row, setRow] = createSignal(rowOf(paused()));
    render(() => <Pane api={fake.api} row={row} />);
    await settleReads();
    expect(screen.getByText("Mozilla/5.0")).toBeTruthy();

    fake.keychain.failure = "credentials_unreadable";
    setRow({ ...rowOf(paused()), revision: 1 });
    await settleReads();

    expect(screen.getByRole("alert")).toBeTruthy();
    expect(screen.queryByText("Mozilla/5.0")).toBeNull();
    expect(screen.queryByText("Link")).toBeNull();
    expect(screen.queryByRole("button", { name: "Copy request" })).toBeNull();
    expect(screen.getByRole("button", { name: "Edit…" })).toBeTruthy();
  });

  it("shows the job's own speed limit, and the new one once the engine reports the job updated", async () => {
    const fake = engine({ j1: SAVED });
    const [row, setRow] = createSignal(rowOf(paused()));
    render(() => <Pane api={fake.api} row={row} />);
    await settleReads();
    expect(screen.getByText("Speed limit").nextElementSibling?.textContent).toBe("None");

    setRow({ ...rowOf(paused("j1")), job: job("j1", { state: "paused", downloadLimit: 750_000 }), revision: 1 });
    await settleReads();

    expect(screen.getByText("Speed limit").nextElementSibling?.textContent).toBe("750 KB/s");
    expect(fake.reads).toHaveLength(2);
  });

  it("says why it could not copy the request, in the words of the copy failure", async () => {
    const user = person();
    const fake = engine({ j1: SAVED });
    render(() => <Pane api={fake.api} row={() => rowOf(paused())} />);
    await settleReads();
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("the document is not focused"));

    await user.click(screen.getByRole("button", { name: "Copy request" }));

    expect(toasts.items.map((toast) => plain(toast.message))).toContain("Couldn't copy the request: the document is not focused");
  });
});
