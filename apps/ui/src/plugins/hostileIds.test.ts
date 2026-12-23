// Field ids are chosen by the plugin, so ids that name a plain object's own
// machinery must behave like any other id from opening a form to sending it.
// The order is the gated gateway's answers and the gated `send`.

import { describe, expect, it } from "vitest";

import { flush, GatedPlugins } from "../testing/gatedPlugins";
import { ManualScheduler } from "../testing/manualScheduler";
import { fieldsAt } from "./decodeFields";
import { problemsOf, startForm } from "./form";
import { JsonReader } from "./json";
import { FormSession } from "./session";

const HOSTILE = ["constructor", "toString", "isPrototypeOf", "hasOwnProperty", "valueOf"];

const FIELDS = fieldsAt(
  new JsonReader(
    {
      fields: [
        { id: "constructor", type: "string", label: "A", required: true },
        { id: "toString", type: "select", label: "B", optionsFrom: "things", required: true },
        { id: "isPrototypeOf", type: "string", label: "C" },
        { id: "hasOwnProperty", type: "bool", label: "D", default: true },
        { id: "valueOf", type: "string", label: "E", default: "v" },
      ],
    },
    "form",
  ),
  "fields",
);

function open(saved: Record<string, unknown> = {}) {
  const plugins = new GatedPlugins();
  const sends: Record<string, unknown>[] = [];
  const session = new FormSession({
    gateway: plugins.gateway,
    scheduler: new ManualScheduler(),
    pluginId: "dev.hostile",
    surface: "settings",
    form: startForm(FIELDS, saved),
    jobIds: [],
    send: (values) => {
      sends.push(values);
      return new Promise(() => undefined);
    },
    onEffects: () => undefined,
    onSent: () => undefined,
  });
  return { plugins, sends, session };
}

describe("plugin-chosen field ids", () => {
  it("keeps every id as the field's own key", () => {
    expect(FIELDS.map((field) => field.id)).toEqual(HOSTILE);
  });

  it("refuses __proto__, which the id grammar does not allow", () => {
    expect(() => fieldsAt(new JsonReader({ fields: [{ id: "__proto__", type: "bool", label: "A" }] }, "form"), "fields")).toThrow("`form.fields[0].id` is not valid");
  });

  it("starts each from its default or from nothing, never from an object's machinery", () => {
    const { session } = open();
    expect(HOSTILE.map((id) => session.view.form.values.get(id))).toEqual([undefined, undefined, undefined, true, "v"]);
    expect(problemsOf(session.view.form).get("isPrototypeOf")).toBeUndefined();
  });

  it("reads saved values only when the engine sent them", () => {
    const { session } = open(JSON.parse('{"isPrototypeOf": "saved", "constructor": "kept"}') as Record<string, unknown>);
    expect(session.view.form.values.get("isPrototypeOf")).toBe("saved");
    expect(session.view.form.values.get("constructor")).toBe("kept");
    expect(session.view.form.values.get("toString")).toBeUndefined();
  });

  it("asks the option source and takes its choices under the field's id", async () => {
    const { plugins, session } = open();
    const asked = plugins.take("options");
    expect(asked.params).toEqual([{ id: "dev.hostile", fieldId: "toString", surface: "settings", settings: { hasOwnProperty: true, valueOf: "v" } }]);
    asked.answer({ choices: [{ value: "x", label: "X" }] });
    await flush();
    expect(session.view.options.get("toString")).toEqual({ kind: "loaded", choices: [{ value: "x", label: "X" }] });
    expect(session.view.options.get("constructor")).toBeUndefined();
  });

  it("shows the required problems of the ids, and sends each id as an own key once filled", async () => {
    const { plugins, sends, session } = open();
    plugins.take("options").answer({ choices: [{ value: "x", label: "X" }] });
    await flush();
    session.submit();
    expect([...problemsOf(session.view.form).keys()]).toEqual(["constructor", "toString"]);
    expect(sends).toHaveLength(0);
    session.edit("constructor", "a");
    session.edit("toString", "x");
    session.edit("isPrototypeOf", "c");
    session.submit();
    expect(sends).toHaveLength(1);
    expect(JSON.parse(JSON.stringify(sends[0]))).toEqual({ constructor: "a", toString: "x", isPrototypeOf: "c", hasOwnProperty: true, valueOf: "v" });
  });
});
