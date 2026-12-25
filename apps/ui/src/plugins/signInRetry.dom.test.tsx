// What a sign-in started from a failed download's alert retries once it is
// done (FEATURES §5 "Overview"): every download that plugin failed for want
// of it, as the engine has them then, whatever the detail pane shows or
// whether it is there at all. Each test's order is the gated gateway's
// answers and the `plugin.changed` events it delivers.

import { render, screen, within } from "@solidjs/testing-library";
import { createSignal, Show } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { toasts } from "../components";
import { plain } from "../i18n";
import { wholeText } from "../testing/wholeText";
import { DetailPane } from "../detail/DetailPane";
import { createLayout } from "../detail/layout";
import type { JobView } from "../engine/rpc.gen";
import type { Row } from "../jobs/table";
import { job } from "../sidebar/fixtures";
import { failedJobsEngine } from "../testing/failedJobs";
import { answerReads, type FakePlugin, pluginWindow } from "../testing/pluginWindow";
import { rowOf } from "../testing/signIn";
import { person, settleReads } from "../testing/user";

const GITHUB: FakePlugin = { id: "gh", name: "GitHub Releases", document: { version: 1, signInAction: "sign-in" } };
const AUTHORIZE = "https://github.com/login/oauth/authorize?client_id=bw";
const FOR_SIGN_IN = { state: "failed", error: { kind: "auth_required", message: "GitHub needs a token" } } as Partial<JobView>;
const CLICKED = job("j1", FOR_SIGN_IN);
const NOT_FOUND = job("j2", { state: "failed", error: { kind: "http_status", message: "404 Not Found" } } as Partial<JobView>);
/** Which plugin failed each job, by id. */
const FAILED_BY: Readonly<Record<string, string>> = { j1: "gh", j3: "gh", j4: "other" };

const MEMORY = { getItem: () => null, setItem: () => undefined };

/** jsdom has no layout, so nothing resizes. */
class StillObserver {
  observe(): void {}
  disconnect(): void {}
}

beforeEach(() => vi.stubGlobal("ResizeObserver", StillObserver));
afterEach(() => {
  vi.unstubAllGlobals();
  toasts.items.forEach((toast) => toasts.dismiss(toast.id));
});

/** The pane over `rows`, mounted while `isShown`, whose **Retry** retries as the window's does; the engine's jobs are `jobs()` whenever it is asked. */
async function showPane(jobs: () => readonly JobView[], retryRefusal?: unknown) {
  const engine = failedJobsEngine(jobs, retryRefusal === undefined ? {} : { retryRefusal });
  const window = pluginWindow(engine.jobs);
  window.plugins.fields = (entry) => (FAILED_BY[entry.id] === undefined ? {} : { plugin: { id: FAILED_BY[entry.id] ?? "", name: "GitHub Releases" } });
  const [rows, setRows] = createSignal<readonly Row[]>([rowOf(CLICKED)]);
  const [isShown, setShown] = createSignal(true);
  const layout = createLayout(MEMORY);
  render(() =>
    window.wrap(() => (
      <Show when={isShown()}>
        <DetailPane api={engine.api} rows={rows()} queueNames={() => new Map()} layout={layout} sizeBase={1000} onAction={(action, ids) => void (action === "retry" ? engine.jobs.retry(ids) : undefined)} isDimmed={false} hasMenu={false} onMenu={() => undefined} onLeave={() => undefined} attach={() => undefined} />
      </Show>
    )),
  );
  await answerReads(window.plugins, [GITHUB]);
  return { ...window, retried: engine.retried, setRows, setShown };
}

/** Clicks the alert's sign-in, answers it with a sign-in, and opens it. */
async function openSignIn(window: Awaited<ReturnType<typeof showPane>>, signInId = "s1") {
  await person().click(screen.getByRole("button", { name: "Sign in to GitHub Releases" }));
  const invoke = window.plugins.take("invoke");
  expect(invoke.params).toEqual([{ id: "gh", actionId: "sign-in", jobIds: ["j1"], values: {} }]);
  invoke.answer({ effects: [{ kind: "beginSignIn", signInId, url: AUTHORIZE }] });
  await settleReads();
  await person().click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Open" }));
}

const done = (signInId = "s1") => ({ seq: 1, id: "gh", change: "signIn" as const, signIn: { signInId, outcome: "done" as const, effects: [] } });

describe("the downloads a plugin's sign-in retries", () => {
  it.each([
    ["the selection moves to another failed download", (pane: Awaited<ReturnType<typeof showPane>>) => pane.setRows([rowOf(NOT_FOUND)])],
    ["several downloads are selected", (pane: Awaited<ReturnType<typeof showPane>>) => pane.setRows([rowOf(NOT_FOUND), rowOf(CLICKED)])],
    ["nothing is selected", (pane: Awaited<ReturnType<typeof showPane>>) => pane.setRows([])],
    ["the pane is gone", (pane: Awaited<ReturnType<typeof showPane>>) => pane.setShown(false)],
  ])("retries the download it was started from when %s by the time it is done", async (_about, move) => {
    const pane = await showPane(() => [CLICKED, NOT_FOUND]);
    await openSignIn(pane);
    move(pane);
    await settleReads();
    pane.plugins.emit(done());
    await settleReads();
    expect(pane.retried).toEqual([["j1"]]);
  });

  it("retries nothing, and says nothing, when the download was removed before the sign-in was done", async () => {
    let jobs: readonly JobView[] = [CLICKED, NOT_FOUND];
    const pane = await showPane(() => jobs);
    await openSignIn(pane);
    jobs = [NOT_FOUND];
    pane.setRows([rowOf(NOT_FOUND)]);
    pane.plugins.emit(done());
    await settleReads();
    expect(pane.retried).toEqual([]);
    expect(toasts.items).toEqual([]);
  });

  it("retries every download the plugin failed for want of a sign-in, once, and none another plugin failed", async () => {
    const pane = await showPane(() => [CLICKED, NOT_FOUND, job("j3", FOR_SIGN_IN), job("j4", FOR_SIGN_IN)]);
    await openSignIn(pane);
    pane.plugins.emit(done());
    await settleReads();
    expect(pane.retried).toEqual([["j1", "j3"]]);
  });

  it("says why the downloads were not retried when the engine refuses", async () => {
    const pane = await showPane(() => [CLICKED], new Error("the engine is busy"));
    await openSignIn(pane);
    pane.plugins.emit(done());
    await settleReads();
    expect(toasts.items.map((toast) => plain(toast.message))).toEqual(["Signed in to GitHub Releases, but Bitwire couldn't retry its downloads: the engine is busy."]);
  });

  it.each([
    ["disabled", "Signing in to GitHub Releases stopped: it was turned off."],
    ["uninstalled", "Signing in to GitHub Releases stopped: it was uninstalled."],
  ] as const)("closes the open sign-in of a plugin %s, says so, and retries nothing", async (change, words) => {
    const pane = await showPane(() => [CLICKED]);
    await openSignIn(pane);
    expect(screen.getByText(wholeText("Finish signing in to GitHub Releases in your browser."))).toBeTruthy();
    pane.plugins.emit({ seq: 1, id: "gh", change });
    await settleReads();
    expect(screen.queryByText(wholeText("Finish signing in to GitHub Releases in your browser."))).toBeNull();
    expect(toasts.items.map((toast) => plain(toast.message))).toEqual([words]);
    pane.plugins.emit(done());
    await settleReads();
    expect(pane.retried).toEqual([]);
  });

  it("drops the question about a sign-in whose plugin is turned off before Open", async () => {
    const pane = await showPane(() => [CLICKED]);
    await person().click(screen.getByRole("button", { name: "Sign in to GitHub Releases" }));
    pane.plugins.take("invoke").answer({ effects: [{ kind: "beginSignIn", signInId: "s1", url: AUTHORIZE }] });
    await settleReads();
    pane.plugins.emit({ seq: 1, id: "gh", change: "disabled" });
    await settleReads();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(pane.opened).toEqual([]);
    expect(toasts.items.map((toast) => plain(toast.message))).toEqual(["Signing in to GitHub Releases stopped: it was turned off."]);
  });
});
