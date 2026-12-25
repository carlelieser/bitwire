import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { createRoot } from "solid-js";

import { fresh, existing, gatedEngine, openForm, refusal } from "../testing/duplicateEngine";
import { createDuplicateCheck } from "./duplicates";
import { checking } from "./model";
import { createRowStore } from "./rows";
import { ManualScheduler } from "../testing/manualScheduler";
import { MAX_DUPLICATE_ROWS } from "./duplicateAsk";
import { PROBE_DELAY_MS } from "./prober";

const LINK = "https://files.example/a.iso";
const OTHER = "https://files.example/b.iso";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const settle = () => vi.advanceTimersByTimeAsync(0);

function open(text: string) {
  const engine = gatedEngine();
  return { ...engine, ...openForm(engine.api, text) };
}

describe("the duplicate check", () => {
  it("shows the duplicate line when the reply comes, and holds Download for nothing meanwhile", async () => {
    const { form, asked, inputs } = open(LINK);
    await settle();

    expect(inputs()).toEqual([[LINK]]);
    expect(form.row(LINK)?.duplicate).toBeUndefined();
    expect(form.canSubmit()).toBe(true);

    asked[0]?.answer([existing("j1")]);
    await settle();

    expect(form.row(LINK)?.duplicate).toEqual({ of: { id: "j1", state: "paused" }, choice: "skip" });
  });

  it("leaves a fresh link and a link the engine takes for a repeat without a line", async () => {
    const { form, asked } = open(`${LINK}\n${OTHER}`);
    await settle();

    asked[0]?.answer([fresh, { kind: "repeat", of: 0 }]);
    await settle();

    expect([LINK, OTHER].map((input) => form.row(input)?.duplicate)).toEqual([undefined, undefined]);
  });

  it("drops a reply for a row that was edited away, and shows the new row's own answer", async () => {
    const { form, asked, inputs } = open(LINK);
    await settle();

    form.edit(OTHER);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    expect(inputs()).toEqual([[LINK], [OTHER]]);

    asked[0]?.answer([existing("j1")]);
    await settle();
    expect(form.row(OTHER)?.duplicate).toBeUndefined();

    asked[1]?.answer([existing("j2")]);
    await settle();
    expect(form.row(OTHER)?.duplicate?.of.id).toBe("j2");
  });

  it("drops a reply for a link that left and came back, and shows the answer asked for the second time", async () => {
    const { form, asked, inputs } = open(LINK);
    await settle();
    form.edit(OTHER);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    form.edit(LINK);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    expect(inputs()).toEqual([[LINK], [OTHER], [LINK]]);

    asked[0]?.answer([existing("old")]);
    await settle();
    expect(form.row(LINK)?.duplicate).toBeUndefined();

    asked[2]?.answer([existing("new")]);
    await settle();
    expect(form.row(LINK)?.duplicate?.of.id).toBe("new");
  });

  it("does not ask an answered row again after a call of its check failed, so its line and the person's choice stay", async () => {
    const links = Array.from({ length: MAX_DUPLICATE_ROWS + 1 }, (_, index) => `https://files.example/f${index}.iso`);
    const { form, asked, inputs } = open(links.join("\n"));
    await settle();
    asked[0]?.answer(links.slice(0, MAX_DUPLICATE_ROWS).map((_, index) => (index === 0 ? existing("j1") : fresh)));
    await settle();
    asked[1]?.refuse(refusal());
    await settle();
    form.choose(links[0] as string, "add");

    form.append(OTHER);
    await settle();
    expect(inputs().slice(2)).toEqual([[links[MAX_DUPLICATE_ROWS], OTHER]]);
    asked[2]?.answer([fresh, fresh]);
    await settle();

    expect(form.row(links[0] as string)?.duplicate).toEqual({ of: { id: "j1", state: "paused" }, choice: "add" });
  });

  it("asks only about rows it has not asked about, in calls of at most 500", async () => {
    const links = Array.from({ length: MAX_DUPLICATE_ROWS + 1 }, (_, index) => `https://files.example/f${index}.iso`);
    const { form, asked, inputs } = open(links.join("\n"));
    await settle();
    asked[0]?.answer(links.slice(0, MAX_DUPLICATE_ROWS).map(() => fresh));
    await settle();
    asked[1]?.answer([fresh]);
    await settle();

    form.append(OTHER);
    await settle();

    expect(inputs().map((call) => call.length)).toEqual([MAX_DUPLICATE_ROWS, 1, 1]);
  });

  it("never asks about a link longer than the engine takes", async () => {
    const long = `https://files.example/${"a".repeat(70_000)}`;
    const { inputs } = open(`${long}\n${LINK}`);
    await settle();

    expect(inputs()).toEqual([[LINK]]);
  });
});

describe("a duplicate answer for a row that already holds a choice", () => {
  it("keeps the choice the person made", async () => {
    const { api, asked } = gatedEngine();
    const rows = createRowStore();
    rows.replace([LINK], checking);
    rows.update(LINK, (entry) => ({ ...entry, duplicate: { of: { id: "j1", state: "paused" }, choice: "add" } }));
    const check = createRoot(() => createDuplicateCheck({ api, rows, scheduler: new ManualScheduler() }));

    check.rowsChanged();
    asked[0]?.answer([existing("j1")]);
    await settle();

    expect(rows.row(LINK)?.duplicate?.choice).toBe("add");
  });
});
