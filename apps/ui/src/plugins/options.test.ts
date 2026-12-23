// Option sources: what decides each test's order is the gated gateway, whose
// calls answer only when the test says, and the manual scheduler.

import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { flush, GatedPlugins } from "../testing/gatedPlugins";
import { ManualScheduler } from "../testing/manualScheduler";
import { choicesFrom, OPTIONS_DELAY_MS, type OptionsDeps, OptionsLoader, type OptionsState } from "./options";

function setup(where: Pick<OptionsDeps, "surface" | "row"> = { surface: "settings" }) {
  const plugins = new GatedPlugins();
  const scheduler = new ManualScheduler();
  const states: Record<string, OptionsState> = {};
  const loader = new OptionsLoader({ gateway: plugins.gateway, scheduler, pluginId: "dev.example", ...where, onChange: (id, state) => void (states[id] = state) });
  return { plugins, scheduler, states, loader };
}

const choices = (...values: string[]) => ({ choices: values.map((value) => ({ value, label: value.toUpperCase() })) });

describe("OptionsLoader", () => {
  it("asks a source as soon as its field is shown, with the form's values", async () => {
    const { plugins, states, loader } = setup();
    loader.show(["repo"], { owner: "ada" });
    expect(states.repo).toEqual({ kind: "loading" });
    const call = plugins.take("options");
    expect(call.params).toEqual([{ id: "dev.example", fieldId: "repo", surface: "settings", settings: { owner: "ada" } }]);
    call.answer(choices("a"));
    await flush();
    expect(states.repo).toEqual({ kind: "loaded", choices: [{ value: "a", label: "A" }] });
  });

  it("tells the source where its field is and, for an add-dialog row, the row", () => {
    const { plugins, loader } = setup({ surface: "addDialog/releases", row: { link: "https://github.com/a/b/releases/tag/v1", mime: "text/html" } });
    loader.show(["asset"], { platform: "linux" });
    expect(plugins.take("options").params).toEqual([{ id: "dev.example", fieldId: "asset", surface: "addDialog/releases", row: { link: "https://github.com/a/b/releases/tag/v1", mime: "text/html" }, settings: { platform: "linux" } }]);
  });

  it("keeps an answer until the settings change, then asks again once they hold still", async () => {
    const { plugins, scheduler, loader } = setup();
    loader.show(["repo"], { owner: "ada" });
    plugins.take("options").answer(choices("a"));
    await flush();
    loader.show(["repo"], { owner: "ada" });
    expect(plugins.waiting("options")).toHaveLength(0);
    loader.show(["repo"], { owner: "b" });
    loader.show(["repo"], { owner: "bo" });
    scheduler.advance(OPTIONS_DELAY_MS - 1);
    expect(plugins.waiting("options")).toHaveLength(0);
    scheduler.advance(1);
    expect(plugins.take("options").params).toEqual([{ id: "dev.example", fieldId: "repo", surface: "settings", settings: { owner: "bo" } }]);
  });

  it("drops an answer to an older question", async () => {
    const { plugins, scheduler, states, loader } = setup();
    loader.show(["repo"], { owner: "ada" });
    const old = plugins.take("options");
    loader.show(["repo"], { owner: "bob" });
    scheduler.advance(OPTIONS_DELAY_MS);
    const current = plugins.take("options");
    current.answer(choices("new"));
    old.answer(choices("old"));
    await flush();
    expect(states.repo).toEqual({ kind: "loaded", choices: [{ value: "new", label: "NEW" }] });
  });

  it("drops an answer that arrives while a change waits to be asked", async () => {
    const { plugins, states, loader } = setup();
    loader.show(["repo"], { owner: "ada" });
    const old = plugins.take("options");
    loader.show(["repo"], { owner: "bob" });
    old.answer(choices("old"));
    await flush();
    expect(states.repo).toEqual({ kind: "loading" });
  });

  it("says why a source failed and asks again on Retry", async () => {
    const { plugins, states, loader } = setup();
    loader.show(["repo"], {});
    plugins.take("options").refuse(new EngineError({ code: 1401, message: "GitHub is rate limiting requests.", data: { kind: "plugin" } }));
    await flush();
    expect(states.repo).toEqual({ kind: "failed", reason: "GitHub is rate limiting requests." });
    loader.retry("repo");
    expect(states.repo).toEqual({ kind: "loading" });
    expect(plugins.waiting("options")).toHaveLength(1);
  });

  it("cleans and cuts a plugin's words for why its source failed", async () => {
    const { plugins, states, loader } = setup();
    loader.show(["repo"], {});
    plugins.take("options").refuse(new EngineError({ code: 1401, message: `\u202Eevil\u0007${"x".repeat(100_000)}`, data: { kind: "plugin" } }));
    await flush();
    const reason = states.repo?.kind === "failed" ? states.repo.reason : "";
    expect(reason.startsWith("evilx")).toBe(true);
    expect([...reason]).toHaveLength(500);
  });

  it("asks nothing and drops answers once stopped", async () => {
    const { plugins, scheduler, states, loader } = setup();
    loader.show(["repo"], { owner: "ada" });
    const call = plugins.take("options");
    loader.show(["repo"], { owner: "bob" });
    loader.stop();
    scheduler.advance(OPTIONS_DELAY_MS);
    call.answer(choices("a"));
    await flush();
    expect(plugins.waiting("options")).toHaveLength(0);
    expect(states.repo).toEqual({ kind: "loading" });
  });

  it("asks a field hidden before its change was asked again when it shows", () => {
    const { plugins, loader } = setup();
    loader.show(["repo"], { owner: "ada" });
    plugins.take("options");
    loader.show(["repo"], { owner: "bob" });
    loader.show([], { owner: "bob" });
    loader.show(["repo"], { owner: "bob" });
    expect(plugins.take("options").params).toEqual([{ id: "dev.example", fieldId: "repo", surface: "settings", settings: { owner: "bob" } }]);
  });
});

describe("choicesFrom", () => {
  it("keeps well-formed choices, shown as text and bounded", () => {
    const raw = [{ value: "a", label: "<b>A</b>\u200B" }, { value: 1, label: "x" }, "plain", ...Array.from({ length: 600 }, (_, index) => ({ value: `v${index}`, label: "L" }))];
    const found = choicesFrom(raw);
    expect(found[0]).toEqual({ value: "a", label: "<b>A</b>" });
    expect(found).toHaveLength(498);
  });
});
