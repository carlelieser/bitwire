// An open form's life. Each test's order is the gated gateway's answers and
// the gated `send`, both answered only when the test says.

import { describe, expect, it } from "vitest";

import { EngineError, LinkError } from "../engine/errors";
import { flush, GatedPlugins } from "../testing/gatedPlugins";
import { ManualScheduler } from "../testing/manualScheduler";
import { fieldsAt } from "./decodeFields";
import type { Effect } from "./effects";
import { startForm } from "./form";
import { JsonReader } from "./json";
import type { Field } from "./schema";
import { FormSession } from "./session";

const fieldsOf = (fields: unknown[]): Field[] => fieldsAt(new JsonReader({ fields }, "form"), "fields");

const FIELDS = fieldsOf([
  { id: "topic", type: "string", label: "Topic", required: true },
  { id: "repo", type: "select", label: "Repo", optionsFrom: "repos" },
  { id: "test", type: "button", label: "Send a test", action: "test" },
]);

function setup(fields: Field[] = FIELDS) {
  const plugins = new GatedPlugins();
  const sends: { values: Record<string, unknown>; answer: (effects?: unknown[]) => void; refuse: (error: unknown) => void }[] = [];
  const effects: Effect[][] = [];
  let closed = 0;
  const session = new FormSession({
    gateway: plugins.gateway,
    scheduler: new ManualScheduler(),
    pluginId: "dev.ntfy",
    surface: "settings",
    form: startForm(fields),
    jobIds: ["j1"],
    send: (values) => new Promise((answer, refuse) => sends.push({ values, answer, refuse })),
    onEffects: (list) => void effects.push(list),
    onSent: () => void (closed += 1),
  });
  return { plugins, sends, effects, session, closed: () => closed };
}

describe("FormSession", () => {
  it("loads option sources when it opens", () => {
    const { plugins, session } = setup();
    expect(session.view.options.get("repo")).toEqual({ kind: "loading" });
    expect(plugins.waiting("options")).toHaveLength(1);
  });

  it("sends nothing while its own checks fail, and shows every problem", () => {
    const { sends, session } = setup();
    session.submit();
    expect(sends).toHaveLength(0);
    expect(session.view.form.isSubmitted).toBe(true);
    expect(session.view.pending).toEqual({ kind: "none" });
  });

  it("is busy while it sends, takes no second send, and closes with the effects in order", async () => {
    const { sends, effects, session, closed } = setup();
    session.edit("topic", "news");
    session.submit();
    session.submit();
    expect(session.view.pending).toEqual({ kind: "send" });
    expect(sends).toHaveLength(1);
    expect(sends[0]?.values).toEqual({ topic: "news" });
    sends[0]?.answer([{ kind: "copyText", text: "1" }, { kind: "refresh" }]);
    await flush();
    expect(effects).toEqual([[{ kind: "copyText", text: "1" }, { kind: "refresh" }]]);
    expect(closed()).toBe(1);
  });

  it("puts a refused value under its field, and keeps the form open", async () => {
    const { sends, session, closed } = setup();
    session.edit("topic", "taken");
    session.submit();
    sends[0]?.refuse(new EngineError({ code: 1104, message: "That topic is someone else's.", data: { kind: "invalid_input", path: "values.topic" } }));
    await flush();
    expect(Object.fromEntries(session.view.form.refusals)).toEqual({ topic: "That topic is someone else's." });
    expect(session.view.failure).toBeUndefined();
    expect(closed()).toBe(0);
  });

  it("tells a plugin's refusal from a lost engine by their data, keeping the message as the reason", async () => {
    const { sends, session } = setup();
    session.edit("topic", "news");
    session.submit();
    sends[0]?.refuse(new EngineError({ code: 1401, message: "invalid_input: the server said no", data: { kind: "plugin" } }));
    await flush();
    expect(session.view.failure).toEqual({ kind: "plugin", reason: "invalid_input: the server said no" });
    session.submit();
    sends[1]?.refuse(new LinkError({ kind: "notConnected" }));
    await flush();
    expect(session.view.failure).toEqual({ kind: "other", reason: "Bitwire isn't connected to the engine." });
  });

  it("cleans and cuts the words of a plugin's refusal before the sheet shows them", async () => {
    const { sends, session } = setup();
    session.edit("topic", "news");
    session.submit();
    sends[0]?.refuse(new EngineError({ code: 1401, message: `\u202Eno\u2029${"z".repeat(100_000)}`, data: { kind: "plugin" } }));
    await flush();
    const failure = session.view.failure;
    const reason = failure !== undefined && "reason" in failure ? failure.reason : "";
    expect(reason.startsWith("no\nz")).toBe(true);
    expect([...reason]).toHaveLength(500);
  });

  it("runs a button with the form's values now and performs its effects without closing", async () => {
    const { plugins, effects, session, closed } = setup();
    session.edit("topic", "news");
    session.press("test");
    expect(session.view.pending).toEqual({ kind: "button", fieldId: "test" });
    const call = plugins.take("invoke");
    expect(call.params).toEqual([{ id: "dev.ntfy", actionId: "test", jobIds: ["j1"], values: { topic: "news" } }]);
    call.answer({ effects: [{ kind: "showToast", message: "Sent" }] });
    await flush();
    expect(effects).toEqual([[{ kind: "showToast", tone: "info", message: "Sent" }]]);
    expect(session.view.pending).toEqual({ kind: "none" });
    expect(closed()).toBe(0);
  });

  it("never gives a button's action a typed secret, which only plugin.setSettings is sent", () => {
    const { plugins, session } = setup(fieldsOf([{ id: "token", type: "secret", label: "Token" }, { id: "topic", type: "string", label: "Topic" }, { id: "test", type: "button", label: "Test", action: "test" }]));
    session.edit("token", "hunter2");
    session.edit("topic", "news");
    session.press("test");
    expect(plugins.take("invoke").params).toEqual([{ id: "dev.ntfy", actionId: "test", jobIds: ["j1"], values: { topic: "news" } }]);
  });

  it("never asks an option source with a typed secret", () => {
    const { plugins, session } = setup(fieldsOf([{ id: "token", type: "secret", label: "Token" }, { id: "repo", type: "select", label: "Repo", optionsFrom: "repos" }]));
    plugins.take("options");
    session.edit("token", "hunter2");
    session.retryOptions("repo");
    expect(plugins.take("options").params).toEqual([{ id: "dev.ntfy", fieldId: "repo", surface: "settings", settings: {} }]);
  });

  it("sends a typed secret with the settings it saves", async () => {
    const { sends, session } = setup(fieldsOf([{ id: "token", type: "secret", label: "Token" }]));
    session.edit("token", "hunter2");
    session.submit();
    expect(sends[0]?.values).toEqual({ token: "hunter2" });
  });

  it("stops sending when the plugin is turned off, drops what was under way, and opens again when it is turned on", async () => {
    const { sends, effects, session, closed } = setup();
    session.edit("topic", "news");
    session.submit();
    session.pluginChanged("disabled");
    expect(session.view).toMatchObject({ availability: "disabled", pending: { kind: "none" } });
    sends[0]?.answer([{ kind: "refresh" }]);
    await flush();
    expect(effects).toEqual([]);
    expect(closed()).toBe(0);
    session.submit();
    expect(sends).toHaveLength(1);
    session.pluginChanged("enabled");
    session.submit();
    expect(sends).toHaveLength(2);
  });

  it("can never send again once the plugin is removed", () => {
    const { sends, session } = setup();
    session.edit("topic", "news");
    session.pluginChanged("uninstalled");
    session.pluginChanged("enabled");
    session.submit();
    expect(session.view.availability).toBe("removed");
    expect(sends).toHaveLength(0);
  });

  it("takes an update's fields, keeping the values that still fit, and asks their sources", () => {
    const { plugins, session } = setup();
    plugins.take("options");
    session.edit("topic", "news");
    session.pluginChanged("updated", fieldsOf([{ id: "topic", type: "string", label: "Topic" }, { id: "branch", type: "select", label: "Branch", optionsFrom: "branches" }]));
    expect(Object.fromEntries(session.view.form.values)).toEqual({ topic: "news", branch: undefined });
    expect(plugins.take("options").params).toEqual([{ id: "dev.ntfy", fieldId: "branch", surface: "settings", settings: { topic: "news" } }]);
  });

  it("does not open a removed form, or a form whose plugin is off, when the plugin updates", () => {
    const off = setup();
    off.session.edit("topic", "news");
    off.session.pluginChanged("disabled");
    off.session.pluginChanged("updated", fieldsOf([{ id: "topic", type: "string", label: "Topic" }]));
    expect(off.session.view.availability).toBe("disabled");
    off.session.submit();
    expect(off.sends).toHaveLength(0);
    const removed = setup();
    removed.session.pluginChanged("uninstalled");
    removed.session.pluginChanged("updated", fieldsOf([{ id: "topic", type: "string", label: "Topic" }]));
    expect(removed.session.view.availability).toBe("removed");
  });

  it("closes the form when the update's description is refused, and keeps it closed", async () => {
    const { plugins, sends, session } = setup();
    const asked = plugins.take("options");
    session.edit("topic", "news");
    session.pluginChanged("updated");
    expect(session.view.availability).toBe("refused");
    asked.answer({ choices: [{ value: "late", label: "Late" }] });
    await flush();
    expect(session.view.options.get("repo")).toEqual({ kind: "loading" });
    session.pluginChanged("enabled");
    session.submit();
    expect(session.view.availability).toBe("refused");
    expect(sends).toHaveLength(0);
  });

  it("applies nothing that answers after it closed", async () => {
    const { sends, effects, session, closed } = setup();
    session.edit("topic", "news");
    session.submit();
    session.close();
    sends[0]?.answer([{ kind: "refresh" }]);
    await flush();
    expect(effects).toEqual([]);
    expect(closed()).toBe(0);
  });
});
