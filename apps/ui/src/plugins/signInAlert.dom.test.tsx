// The detail pane's **Sign in to {plugin}** for a download a plugin failed
// with `auth_required` (FEATURES §5 "Overview"), by pointer and keyboard: the
// question naming the host, the browser, the sheet, and the job retried only
// once the engine says the sign-in is done. Each test's order is the gated
// gateway's answers and the `plugin.changed` events it delivers.

import { render, screen, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { toasts } from "../components";
import { plain } from "../i18n";
import { wholeText } from "../testing/wholeText";
import { Overview } from "../detail/Overview";
import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { failedJobsEngine } from "../testing/failedJobs";
import { answerReads, type FakePlugin, pluginWindow } from "../testing/pluginWindow";
import { recordingEngine, rowOf } from "../testing/signIn";
import { afterTypedAhead, person, settleReads } from "../testing/user";

const GITHUB: FakePlugin = { id: "gh", name: "GitHub Releases", document: { version: 1, settings: [{ id: "sign-in", type: "button", label: "Sign in", action: "sign-in" }], signInAction: "sign-in" } };
const AUTHORIZE = "https://github.com/login/oauth/authorize?client_id=bw&redirect_uri=http%3A%2F%2F127.0.0.1%3A5123%2Fcallback";
const FAILED = job("j1", { state: "failed", error: { kind: "auth_required", message: "GitHub needs a token" } } as Partial<JobView>);

afterEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

async function showFailed(plugins: FakePlugin[] = [GITHUB], entry: JobView = FAILED) {
  const engine = failedJobsEngine(() => [entry]);
  const window = pluginWindow(engine.jobs);
  window.plugins.fields = () => ({ plugin: { id: "gh", name: "GitHub Releases" } });
  render(() => window.wrap(() => <Overview api={engine.api} row={rowOf(entry)} detail={undefined} queueName={undefined} onReveal={() => undefined} sizeBase={1000} isDisabled={false} onCommand={() => undefined} />));
  await answerReads(window.plugins, plugins);
  return { ...window, retried: engine.retried };
}

describe("a download a plugin failed for want of a sign-in", () => {
  it("offers the plugin's sign-in in its alert, and keeps the app's own words without that plugin's sign-in", async () => {
    await showFailed();
    expect(screen.getByText(wholeText("GitHub Releases needs you to sign in."))).toBeTruthy();
    expect(screen.getByRole("button", { name: "Sign in to GitHub Releases" })).toBeTruthy();
  });

  it("asks before opening the sign-in, naming its host, opens it on Open, and retries once the engine says it is done", async () => {
    const window = await showFailed();
    await person().click(screen.getByRole("button", { name: "Sign in to GitHub Releases" }));
    const call = window.plugins.take("invoke");
    expect(call.params).toEqual([{ id: "gh", actionId: "sign-in", jobIds: ["j1"], values: {} }]);
    call.answer({ effects: [{ kind: "beginSignIn", signInId: "s1", url: AUTHORIZE }] });
    await settleReads();
    const question = screen.getByRole("alertdialog", { name: "From GitHub Releases Sign in to GitHub Releases?" });
    expect(within(question).getByText(wholeText("GitHub Releases wants to open github.com in your browser."))).toBeTruthy();
    expect(window.opened).toEqual([]);
    await afterTypedAhead();
    await person().tab();
    await person().keyboard("{Enter}");
    expect(window.opened).toEqual([AUTHORIZE]);
    expect(screen.getByText(wholeText("Finish signing in to GitHub Releases in your browser."))).toBeTruthy();
    expect(window.retried).toEqual([]);
    window.plugins.emit({ seq: 1, id: "gh", change: "signIn", signIn: { signInId: "s1", outcome: "done", effects: [{ kind: "showToast", message: "Signed in as ada." }] } });
    await settleReads();
    expect(screen.queryByText(wholeText("Finish signing in to GitHub Releases in your browser."))).toBeNull();
    expect(toasts.items.map((toast) => plain(toast.message))).toContain("Signed in as ada.");
    expect(window.retried).toEqual([["j1"]]);
  });

  it("asks a second sign-in after the first, showing the first's sheet once no question is asked, and finishes each by its own id", async () => {
    const window = await showFailed();
    const signIn = screen.getByRole("button", { name: "Sign in to GitHub Releases" });
    await person().click(signIn);
    window.plugins.take("invoke").answer({ effects: [{ kind: "beginSignIn", signInId: "s1", url: `${AUTHORIZE}&state=1` }] });
    await settleReads();
    signIn.click();
    window.plugins.take("invoke").answer({ effects: [{ kind: "beginSignIn", signInId: "s2", url: `${AUTHORIZE}&state=2` }] });
    await settleReads();
    const question = () => screen.getByRole("alertdialog", { name: "From GitHub Releases Sign in to GitHub Releases?" });
    await person().click(within(question()).getByRole("button", { name: "Open" }));
    expect(screen.queryByText(wholeText("Finish signing in to GitHub Releases in your browser."))).toBeNull();
    expect(question().contains(document.activeElement)).toBe(true);
    await afterTypedAhead();
    await person().keyboard("{Tab}{Enter}");
    expect(window.opened).toEqual([`${AUTHORIZE}&state=1`, `${AUTHORIZE}&state=2`]);
    window.plugins.emit({ seq: 1, id: "gh", change: "signIn", signIn: { signInId: "s2", outcome: "done", effects: [] } });
    await settleReads();
    expect(window.retried).toEqual([["j1"]]);
    expect(screen.getByText(wholeText("Finish signing in to GitHub Releases in your browser."))).toBeTruthy();
    window.plugins.emit({ seq: 2, id: "gh", change: "signIn", signIn: { signInId: "s1", outcome: "done", effects: [] } });
    await settleReads();
    expect(screen.queryByText(wholeText("Finish signing in to GitHub Releases in your browser."))).toBeNull();
    expect(window.retried).toEqual([["j1"]]);
  });

  it.each([
    ["failed", "Signing in to GitHub Releases didn't finish."],
    ["expired", "Signing in to GitHub Releases stopped after 10 minutes."],
  ] as const)("says a sign-in that %s ended so, and does not retry", async (outcome, words) => {
    const window = await showFailed();
    await person().click(screen.getByRole("button", { name: "Sign in to GitHub Releases" }));
    window.plugins.take("invoke").answer({ effects: [{ kind: "beginSignIn", signInId: "s1", url: AUTHORIZE }] });
    await settleReads();
    await person().click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Open" }));
    window.plugins.emit({ seq: 1, id: "gh", change: "signIn", signIn: { signInId: "s1", outcome, effects: [] } });
    await settleReads();
    expect(toasts.items.map((toast) => plain(toast.message))).toEqual([words]);
    expect(window.retried).toEqual([]);
  });

  it("starts nothing when the question is cancelled, and retries nothing once the sheet is cancelled", async () => {
    const window = await showFailed();
    await person().click(screen.getByRole("button", { name: "Sign in to GitHub Releases" }));
    window.plugins.take("invoke").answer({ effects: [{ kind: "beginSignIn", signInId: "s1", url: AUTHORIZE }] });
    await settleReads();
    await person().click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Cancel" }));
    expect(window.opened).toEqual([]);
    await person().click(screen.getByRole("button", { name: "Sign in to GitHub Releases" }));
    window.plugins.take("invoke").answer({ effects: [{ kind: "beginSignIn", signInId: "s2", url: AUTHORIZE }] });
    await settleReads();
    await person().click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Open" }));
    await person().click(screen.getByRole("button", { name: "Cancel" }));
    window.plugins.emit({ seq: 1, id: "gh", change: "signIn", signIn: { signInId: "s2", outcome: "done", effects: [] } });
    await settleReads();
    expect(window.retried).toEqual([]);
  });

  it("says why the plugin's sign-in couldn't run, without retrying", async () => {
    const window = await showFailed();
    await person().click(screen.getByRole("button", { name: "Sign in to GitHub Releases" }));
    window.plugins.take("invoke").refuse(new Error("the plugin is busy"));
    await settleReads();
    expect(toasts.items.map((toast) => plain(toast.message))).toEqual(["GitHub Releases couldn't run Sign in to GitHub Releases: the plugin is busy."]);
    expect(window.retried).toEqual([]);
  });

  it.each([
    ["the plugin declares no sign-in", { ...GITHUB, document: { version: 1 } }],
    ["the plugin is turned off", { ...GITHUB, status: "disabled" as const }],
  ])("keeps the app's own alert when %s", async (_about, plugin) => {
    await showFailed([plugin]);
    expect(screen.queryByRole("button", { name: "Sign in to GitHub Releases" })).toBeNull();
    expect(screen.queryByText(wholeText("GitHub Releases needs you to sign in."))).toBeNull();
  });

  it("names a hostile plugin cleaned and cut in its alert and button", async () => {
    const window = pluginWindow();
    const hostile = `\u202E<b>${"x".repeat(100_000)}</b>`;
    window.plugins.fields = () => ({ plugin: { id: "gh", name: hostile } });
    render(() => window.wrap(() => <Overview api={recordingEngine().api} row={rowOf(FAILED)} detail={undefined} queueName={undefined} onReveal={() => undefined} sizeBase={1000} isDisabled={false} onCommand={() => undefined} />));
    await answerReads(window.plugins, [GITHUB]);
    const button = screen.getByRole("button", { name: /^Sign in to / });
    expect(button.textContent ?? "").not.toMatch(/\u202E/u);
    expect([...(button.textContent ?? "")].length).toBeLessThanOrEqual("Sign in to ".length + 80);
    expect(document.querySelector(".bw-inline-alert b, [role=alert] b")).toBeNull();
  });
});
