import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { flush, GatedPlugins } from "../testing/gatedPlugins";
import { effectsOf } from "./effects";
import { type EffectPorts, performAll, runAction } from "./perform";

function recordingPorts(fail: { copy?: string; open?: string } = {}) {
  const done: string[] = [];
  const ports: EffectPorts = {
    toast: (message) => void done.push(`toast ${message}`),
    copy: async (text) => {
      if (fail.copy !== undefined) {
        throw new Error(fail.copy);
      }
      done.push(`copy ${text}`);
    },
    openUrl: async (url) => {
      if (fail.open !== undefined) {
        throw new Error(fail.open);
      }
      done.push(`open ${url}`);
    },
    revealJob: (id) => void done.push(`reveal ${id}`),
    showForm: (form, actionId) => void done.push(`form ${form.title} for ${actionId}`),
    beginSignIn: (id, url) => void done.push(`sign in ${id} at ${url}`),
    refresh: () => void done.push("refresh"),
  };
  return { done, ports };
}

const SOURCE = { pluginName: "GitHub Releases", actionId: "check" };

describe("performAll", () => {
  it("performs every kind of effect in order", async () => {
    const { done, ports } = recordingPorts();
    const effects = effectsOf([
      { kind: "copyText", text: "abc" },
      { kind: "showToast", message: "Copied" },
      { kind: "openUrl", url: "https://example.com" },
      { kind: "revealJob", jobId: "j1" },
      { kind: "showForm", form: { title: "Pick", fields: [], submit: "Use" } },
      { kind: "beginSignIn", signInId: "s1", url: "https://example.com/auth" },
      { kind: "refresh" },
    ]);
    await performAll(effects, ports, SOURCE);
    expect(done).toEqual(["copy abc", "toast Copied", "open https://example.com", "reveal j1", "form Pick for check", "sign in s1 at https://example.com/auth", "refresh"]);
  });

  it("says what it refused, naming the plugin", async () => {
    const { done, ports } = recordingPorts();
    await performAll(effectsOf([{ kind: "openUrl", url: "javascript:alert(1)" }, { kind: "showForm", form: {} }, { kind: "beginSignIn", signInId: "s", url: "file:///x" }, { kind: "copyText", text: "x".repeat(70_000) }]), ports, SOURCE);
    expect(done).toEqual([
      "toast Bitwire didn't open a link from GitHub Releases: only web links open.",
      "toast GitHub Releases sent a form Bitwire can't show.",
      "toast Bitwire didn't open the sign-in from GitHub Releases: only web links open.",
      "toast GitHub Releases sent more text than Bitwire copies.",
    ]);
  });

  it("says when copying or opening failed and goes on", async () => {
    const { done, ports } = recordingPorts({ copy: "The clipboard is busy", open: "No browser" });
    await performAll(effectsOf([{ kind: "copyText", text: "a" }, { kind: "openUrl", url: "https://a.example" }, { kind: "refresh" }]), ports, SOURCE);
    expect(done).toEqual(["toast Couldn't copy the text: The clipboard is busy.", "toast Bitwire couldn't open the link: No browser.", "refresh"]);
  });
});

describe("runAction", () => {
  const call = { pluginId: "dev.gh", pluginName: "GitHub Releases", actionId: "copy-checksums", label: "Copy checksums", jobIds: ["j1", "j2"] };

  it("invokes the action for the jobs and performs its effects", async () => {
    const plugins = new GatedPlugins();
    const { done, ports } = recordingPorts();
    const running = runAction(plugins.gateway, call, ports);
    const invoke = plugins.take("invoke");
    expect(invoke.params).toEqual([{ id: "dev.gh", actionId: "copy-checksums", jobIds: ["j1", "j2"], values: {} }]);
    invoke.answer({ effects: [{ kind: "copyText", text: "sums" }] });
    await running;
    expect(done).toEqual(["copy sums"]);
  });

  it("says why it failed in a toast, with the engine's reason", async () => {
    const plugins = new GatedPlugins();
    const { done, ports } = recordingPorts();
    const running = runAction(plugins.gateway, call, ports);
    plugins.take("invoke").refuse(new EngineError({ code: 1402, message: "It may not read your downloads", data: { kind: "capability_denied" } }));
    await flush();
    await running;
    expect(done).toEqual(["toast GitHub Releases couldn't run Copy checksums: It may not read your downloads."]);
  });

  it("cleans and cuts a plugin's words for why the action failed", async () => {
    const plugins = new GatedPlugins();
    const { done, ports } = recordingPorts();
    const running = runAction(plugins.gateway, call, ports);
    plugins.take("invoke").refuse(new EngineError({ code: 1401, message: `\u202Ebad\u2028${"q".repeat(100_000)}`, data: { kind: "plugin" } }));
    await flush();
    await running;
    const toast = done[0] ?? "";
    expect(toast.startsWith("toast GitHub Releases couldn't run Copy checksums: bad\nq")).toBe(true);
    expect(toast.includes("\u202E")).toBe(false);
    expect(toast.length).toBeLessThan(600);
  });
});
