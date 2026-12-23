// A window's plugin runner. Order is the gated gateway's answers.

import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { flush, GatedPlugins } from "../testing/gatedPlugins";
import { effectsOf } from "./effects";
import { PluginRunner } from "./runner";
import { placeOf } from "./signIns";

/** Every job the engine has failed is one `gh` failed for want of a sign-in. */
const WAITING: JobView[] = [job("j1", { state: "failed", error: { kind: "auth_required", message: "sign in" } } as Partial<JobView>)];

function setup(isOpenRefused = false) {
  const plugins = new GatedPlugins();
  plugins.fields = () => ({ plugin: { id: "gh", name: "GitHub Releases" } });
  const done: string[] = [];
  let reloads = 0;
  const runner = new PluginRunner({
    gateway: plugins.gateway,
    contributions: { reload: () => void (reloads += 1) },
    ports: { openWebLink: async (url) => (isOpenRefused ? Promise.reject(new Error("Bitwire opens only web links")) : void done.push(`open ${url}`)) },
    toast: (message) => void done.push(`toast ${message}`),
    copy: async (text) => void done.push(`copy ${text}`),
    jobs: { failed: async () => WAITING, retry: async (ids) => void done.push(`retry ${ids.join(" ")}`) },
  });
  return { plugins, runner, done, reloads: () => reloads };
}

const signInEvent = (signInId: string, outcome: "done" | "failed" = "done") => ({ seq: 1, id: "gh", change: "signIn" as const, signIn: { signInId, outcome, effects: [{ kind: "showToast", message: `${signInId} ${outcome}` }] } });

const GITHUB = { pluginId: "gh", pluginName: "GitHub Releases", actionId: "notes", label: "Release notes…", jobIds: ["j1"] };
const NOTES = { title: "v2.3.0", submit: "Mark as read", fields: [{ id: "note", type: "text", label: "Notes" }] };

describe("PluginRunner", () => {
  it("performs an action's effects through the window: copy, links, reveal, refresh", async () => {
    const { plugins, runner, done, reloads } = setup();
    const revealed: string[] = [];
    runner.onReveal((id) => void revealed.push(id));
    const running = runner.run(GITHUB);
    plugins.take("invoke").answer({ effects: [{ kind: "copyText", text: "sums" }, { kind: "openUrl", url: "https://example.com" }, { kind: "revealJob", jobId: "j9" }, { kind: "refresh" }] });
    await running;
    expect(done).toEqual(["copy sums"]);
    expect(runner.link).toEqual({ pluginName: "GitHub Releases", url: "https://example.com", place: "example.com" });
    runner.confirmLink();
    await flush();
    expect(done).toEqual(["copy sums", "open https://example.com"]);
    expect(runner.link).toBeUndefined();
    expect(revealed).toEqual(["j9"]);
    expect(reloads()).toBe(1);
  });

  it("opens a form an action shows, which sends that action again with its values", async () => {
    const { plugins, runner } = setup();
    const running = runner.run(GITHUB);
    plugins.take("invoke").answer({ effects: [{ kind: "showForm", form: NOTES }] });
    await running;
    expect(runner.form).toMatchObject({ pluginId: "gh", actionId: "notes", form: { title: "v2.3.0", submit: "Mark as read" } });
    const sent = runner.form?.send({ note: "read" });
    const call = plugins.take("invoke");
    expect(call.params).toEqual([{ id: "gh", actionId: "notes", jobIds: ["j1"], values: { note: "read" } }]);
    call.answer({ effects: [{ kind: "refresh" }] });
    expect(await sent).toEqual([{ kind: "refresh" }]);
  });

  it("asks a job's question with job.answer, and says when it can't show one", async () => {
    const { plugins, runner, done } = setup();
    runner.answer("j1", { id: "m", name: "Mirror Finder" }, { title: "Choose a mirror", submit: "Use", fields: [] });
    const sent = runner.form?.send({ mirror: "fra" });
    const call = plugins.take("answer");
    expect(call.params).toEqual(["j1", { mirror: "fra" }]);
    call.answer();
    expect(await sent).toBeUndefined();
    runner.closeForm();
    runner.answer("j1", { id: "m", name: "Mirror Finder" }, { title: 5 });
    expect(runner.form).toBeUndefined();
    expect(done).toEqual(["toast Mirror Finder asked a question Bitwire can't show."]);
  });

  it("turns a plugin on, and says why it couldn't", async () => {
    const { plugins, runner, done } = setup();
    const turning = runner.turnOn({ id: "media", name: "Media Info" });
    plugins.take("enable").refuse(new EngineError({ code: 1401, message: "ffprobe is not installed", data: { kind: "plugin" } }));
    await turning;
    expect(done).toEqual(["toast Couldn't turn on Media Info: ffprobe is not installed."]);
  });

  it("says a plugin's refusal to turn on in its words cleaned and cut", async () => {
    const { plugins, runner, done } = setup();
    const turning = runner.turnOn({ id: "media", name: "Media Info" });
    plugins.take("enable").refuse(new EngineError({ code: 1401, message: `\u202Eno${"r".repeat(10_000)}`, data: { kind: "plugin" } }));
    await turning;
    expect(done[0]).not.toMatch(/\u202E/u);
    expect([...(done[0] ?? "")].length).toBeLessThan(600);
  });

  it("waits for a sign-in in the browser, and performs its effects once it is done", async () => {
    const { plugins, runner, done } = setup();
    const running = runner.run({ ...GITHUB, actionId: "sign-in" });
    plugins.take("invoke").answer({ effects: [{ kind: "beginSignIn", signInId: "s1", url: "https://github.com/login" }] });
    await running;
    expect(runner.signIn).toBeUndefined();
    expect(runner.link).toMatchObject({ place: "github.com", signIn: { signInId: "s1" } });
    runner.confirmLink();
    expect(runner.signIn).toEqual({ pluginId: "gh", pluginName: "GitHub Releases", signInId: "s1" });
    runner.heard({ seq: 1, id: "gh", change: "signIn", signIn: { signInId: "other", outcome: "done", effects: [] } });
    expect(runner.signIn).toBeDefined();
    runner.heard({ seq: 2, id: "gh", change: "signIn", signIn: { signInId: "s1", outcome: "done", effects: [{ kind: "showToast", message: "Signed in." }] } });
    await flush();
    expect(runner.signIn).toBeUndefined();
    expect(done).toEqual(["open https://github.com/login", "toast Signed in."]);
  });

  it("says a sign-in failed or ran out of time, and closes when the link can't open", async () => {
    const { runner, done } = setup(true);
    const ports = runner.portsFor(GITHUB);
    ports.beginSignIn("s1", "https://github.com/login");
    runner.confirmLink();
    await flush();
    expect(runner.signIn).toBeUndefined();
    ports.beginSignIn("s2", "https://github.com/login");
    runner.confirmLink();
    runner.heard({ seq: 1, id: "gh", change: "signIn", signIn: { signInId: "s2", outcome: "expired", effects: [] } });
    await flush();
    const refused = "toast Bitwire couldn't open the sign-in: Bitwire opens only web links.";
    expect(done).toEqual([refused, "toast Signing in to GitHub Releases stopped after 10 minutes.", refused]);
  });

  it("says a sign-in failed in the plugin's name", () => {
    const { runner, done } = setup();
    runner.portsFor(GITHUB).beginSignIn("s1", "https://github.com/login");
    runner.confirmLink();
    runner.heard({ seq: 1, id: "gh", change: "signIn", signIn: { signInId: "s1", outcome: "failed", effects: [] } });
    expect(done).toContain("toast Signing in to GitHub Releases didn't finish.");
  });

  it("opens nothing a plugin asks for until Open, and a cancelled sign-in never starts", async () => {
    const { runner, done } = setup();
    const ports = runner.portsFor(GITHUB);
    await ports.openUrl("https://example.com/a");
    runner.cancelLink();
    ports.beginSignIn("s1", "https://github.com/login");
    runner.cancelLink();
    runner.openLink("https://example.com/b", "GitHub Releases");
    runner.cancelLink();
    await flush();
    expect(done).toEqual([]);
    expect(runner.signIn).toBeUndefined();
  });

  it("keeps the first link asked while another arrives, so the question can't change under the pointer", async () => {
    const { runner, done } = setup();
    const ports = runner.portsFor(GITHUB);
    await ports.openUrl("https://github.com/bitwire");
    await ports.openUrl("https://evil.example/");
    expect(runner.link?.place).toBe("github.com");
    runner.confirmLink();
    await flush();
    expect(done).toEqual(["open https://github.com/bitwire"]);
  });

  it("asks a second sign-in after the first is answered, in the order they came, and keeps each until its own end", async () => {
    const { runner, done } = setup();
    runner.portsFor({ ...GITHUB, isFromFailedJob: true }).beginSignIn("s1", "https://github.com/login/1");
    runner.portsFor(GITHUB).beginSignIn("s2", "https://github.com/login/2");
    expect(runner.link?.signIn?.signInId).toBe("s1");
    runner.confirmLink();
    expect([runner.signIn?.signInId, runner.link?.signIn?.signInId]).toEqual(["s1", "s2"]);
    runner.confirmLink();
    expect([runner.signIn?.signInId, runner.link]).toEqual(["s1", undefined]);
    runner.heard(signInEvent("s2", "failed"));
    runner.heard(signInEvent("s1"));
    await flush();
    expect(runner.signIn).toBeUndefined();
    expect(done).toEqual(["open https://github.com/login/1", "open https://github.com/login/2", "toast Signing in to GitHub Releases didn't finish.", "toast s1 done", "retry j1"]);
  });

  it("keeps a sign-in begun while another's sheet is open, and finds each when it is done, the first's retry included", async () => {
    const { runner, done } = setup();
    runner.portsFor({ ...GITHUB, isFromFailedJob: true }).beginSignIn("s1", "https://github.com/login/1");
    runner.confirmLink();
    runner.portsFor(GITHUB).beginSignIn("s2", "https://github.com/login/2");
    runner.confirmLink();
    expect(runner.signIn?.signInId).toBe("s1");
    runner.heard(signInEvent("s2"));
    await flush();
    expect(runner.signIn?.signInId).toBe("s1");
    runner.heard(signInEvent("s1"));
    await flush();
    expect(done.filter((entry) => !entry.startsWith("open"))).toEqual(["toast s2 done", "toast s1 done", "retry j1"]);
  });

  it("cancels only the sign-in whose sheet is cancelled", async () => {
    const { runner, done } = setup();
    const ports = runner.portsFor({ ...GITHUB, isFromFailedJob: true });
    ports.beginSignIn("s1", "https://github.com/login/1");
    runner.confirmLink();
    ports.beginSignIn("s2", "https://github.com/login/2");
    runner.confirmLink();
    runner.closeSignIn("s1");
    expect(runner.signIn?.signInId).toBe("s2");
    runner.heard(signInEvent("s1"));
    runner.heard(signInEvent("s2"));
    await flush();
    expect(done.filter((entry) => !entry.startsWith("open"))).toEqual(["toast s2 done", "retry j1"]);
  });

  it("retries the failed downloads after a sign-in begun from a form that a failed download's sign-in action showed", async () => {
    const { plugins, runner, done } = setup();
    const running = runner.run({ ...GITHUB, actionId: "sign-in", isFromFailedJob: true });
    plugins.take("invoke").answer({ effects: [{ kind: "showForm", form: { title: "Account", submit: "Continue", fields: [] } }] });
    await running;
    const form = runner.form;
    const sent = form?.send({});
    plugins.take("invoke").answer({ effects: [{ kind: "beginSignIn", signInId: "s1", url: "https://github.com/login" }] });
    await runner.perform(effectsOf((await sent) ?? []), form ?? GITHUB);
    runner.confirmLink();
    runner.heard(signInEvent("s1"));
    await flush();
    expect(done).toEqual(["open https://github.com/login", "toast s1 done", "retry j1"]);
  });

  it("names the host in Punycode with the port the address gives", () => {
    expect(placeOf("https://bücher.example:8443/x")).toBe("xn--bcher-kva.example:8443");
    expect(placeOf("https://example.com:443/")).toBe("example.com");
    expect(placeOf("http://[::1]:8080/")).toBe("[::1]:8080");
  });
});
