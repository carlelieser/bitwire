import { describe, expect, it } from "vitest";

import { fieldsAt } from "./decodeFields";
import { carryOver, edit, pluginValues, predicateSettings, problemsOf, refused, sentValues, shownFields, shownProblems, startForm } from "./form";
import { JsonReader } from "./json";
import type { Field } from "./schema";

const fieldsOf = (fields: unknown[]): Field[] => fieldsAt(new JsonReader({ fields }, "form"), "fields");

const FIELDS = fieldsOf([
  { id: "server", type: "url", label: "Server", default: "https://ntfy.sh" },
  { id: "token", type: "secret", label: "Token", credentialKey: "token" },
  { id: "topic", type: "string", label: "Topic", required: true, maxLength: 8 },
  { id: "repo", type: "select", label: "Repo", optionsFrom: "repos", visibleWhen: "settings.token != ''" },
  { id: "go", type: "button", label: "Test", action: "test" },
  { id: "note", type: "info", label: "Sent over https" },
  { id: "loud", type: "bool", label: "Loud", default: false },
]);

describe("plugin form", () => {
  it("starts from what is saved, else defaults; a saved secret is marked, never filled", () => {
    const form = startForm(FIELDS, { topic: "news", token: true });
    expect(Object.fromEntries(form.values)).toEqual({ server: "https://ntfy.sh", token: undefined, topic: "news", repo: undefined, loud: false });
    expect([...form.savedSecrets]).toEqual(["token"]);
  });

  it("reads a secret as saved or empty in predicates, and hides fields whose visibleWhen fails", () => {
    const empty = startForm(FIELDS);
    expect(predicateSettings(empty)).toMatchObject({ token: "" });
    expect(shownFields(empty).map((field) => field.id)).not.toContain("repo");
    const typed = edit(empty, "token", "abc");
    expect(predicateSettings(typed)).toMatchObject({ token: "saved" });
    expect(shownFields(typed).map((field) => field.id)).toContain("repo");
    expect(shownFields(startForm(FIELDS, { token: true })).map((field) => field.id)).toContain("repo");
  });

  it("shows a problem once the field is edited, or on every field once the form is sent", () => {
    const form = startForm(FIELDS);
    expect(shownProblems(form).size).toBe(0);
    expect(Object.fromEntries(problemsOf(form))).toEqual({ topic: { kind: "required" } });
    expect(Object.fromEntries(shownProblems(edit(form, "topic", "too-long-topic")))).toEqual({ topic: { kind: "tooLong", max: 8 } });
    expect(Object.fromEntries(shownProblems(refused(form, new Map())))).toEqual({ topic: { kind: "required" } });
  });

  it("checks a source's value against its loaded choices only", () => {
    const form = edit(edit(startForm(FIELDS), "token", "abc"), "repo", "gone");
    expect(problemsOf(form).get("repo")).toBeUndefined();
    expect(problemsOf(form, new Map([["repo", [{ value: "kept", label: "Kept" }]]])).get("repo")).toEqual({ kind: "notAChoice" });
  });

  it("sends shown values that are set, keeping a saved secret left empty", () => {
    const form = edit(startForm(FIELDS, { token: true, topic: "news" }), "repo", "r1");
    expect(sentValues(form)).toEqual({ server: "https://ntfy.sh", topic: "news", repo: "r1", loud: false });
    expect(sentValues(edit(form, "token", "new"))).toMatchObject({ token: "new" });
  });

  it("never gives an option source a secret", () => {
    expect(pluginValues(edit(startForm(FIELDS), "token", "abc"))).not.toHaveProperty("token");
  });

  it("drops the engine's refusal of a field once it changes", () => {
    const form = refused(startForm(FIELDS), new Map([["topic", "The topic is taken."]]));
    expect(Object.fromEntries(form.refusals)).toEqual({ topic: "The topic is taken." });
    expect(edit(form, "topic", "other").refusals.size).toBe(0);
  });

  it("keeps values of fields an update kept by id and type", () => {
    const form = edit(edit(startForm(FIELDS), "topic", "news"), "loud", true);
    const next = carryOver(form, fieldsOf([{ id: "topic", type: "string", label: "Topic" }, { id: "loud", type: "string", label: "Loud now text" }]));
    expect(Object.fromEntries(next.values)).toEqual({ topic: "news", loud: undefined });
    expect([...next.touched]).toEqual(["topic", "loud"]);
  });

  it("edits a map as rows, refuses a repeated key, and sends an object", () => {
    const fields = fieldsOf([{ id: "headers", type: "map", label: "Headers", default: { Accept: "*/*" } }]);
    const form = startForm(fields);
    expect(form.values.get("headers")).toEqual([["Accept", "*/*"]]);
    const repeated = edit(form, "headers", [["Accept", "*/*"], ["Accept", "x"]]);
    expect(Object.fromEntries(problemsOf(repeated))).toEqual({ headers: { kind: "duplicateKey", index: 1 } });
    expect(sentValues(edit(form, "headers", [["Accept", "*/*"], ["X-Token", "1"]]))).toEqual({ headers: { Accept: "*/*", "X-Token": "1" } });
  });
});
