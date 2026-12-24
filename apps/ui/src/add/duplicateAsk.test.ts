import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fresh, existing, gatedEngine, openForm, refusal, refusalAt } from "../testing/duplicateEngine";
import { MAX_REFUSED_RETRIES } from "./duplicateAsk";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const link = (index: number) => `https://files.example/f${index}.iso`;
const settle = () => vi.advanceTimersByTimeAsync(0);

function open(count: number) {
  const engine = gatedEngine();
  return { ...engine, ...openForm(engine.api, Array.from({ length: count }, (_, index) => link(index)).join("\n")) };
}

describe("a call the engine refused for one link", () => {
  it.each([["inputs[0]"], ["inputs[0].input"]])("is asked again without the row its path %s names", async (path) => {
    const { form, asked, inputs } = open(2);
    await settle();

    asked[0]?.refuse(refusalAt(path));
    await settle();
    expect(inputs()[1]).toEqual([link(1)]);
    asked[1]?.answer([existing("j1")]);
    await settle();

    expect(form.row(link(1))?.duplicate?.of.id).toBe("j1");
    expect(form.row(link(0))?.duplicate).toBeUndefined();
    expect(form.duplicates.isRefused()).toBe(false);
  });

  it("asks no more when the row it names was the last", async () => {
    const { asked, form } = open(1);
    await settle();

    asked[0]?.refuse(refusalAt("inputs[0]"));
    await settle();

    expect(asked).toHaveLength(1);
    expect(form.duplicates.isRefused()).toBe(false);
  });

  it("stays a failure when its path names a row past the call", async () => {
    const { asked, form } = open(2);
    await settle();

    asked[0]?.refuse(refusalAt("inputs[7]"));
    await settle();

    expect(asked).toHaveLength(1);
    expect(form.duplicates.isRefused()).toBe(true);
  });

  it.each([["inputs"], ["options.directory"], [undefined]])("stays a failure when its path is %s, which names no row", async (path) => {
    const { asked, form } = open(2);
    await settle();

    asked[0]?.refuse(path === undefined ? refusal() : refusalAt(path));
    await settle();

    expect(asked).toHaveLength(1);
    expect(form.duplicates.isRefused()).toBe(true);
  });

  it("is asked again at most three times, then its rows are left without a line and no alert", async () => {
    const { asked, form, scheduler } = open(MAX_REFUSED_RETRIES + 3);
    await settle();

    for (let call = 0; call <= MAX_REFUSED_RETRIES; call += 1) {
      asked[call]?.refuse(refusalAt("inputs[0]"));
      await settle();
    }

    expect(asked).toHaveLength(MAX_REFUSED_RETRIES + 1);
    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
    expect(form.entries().every((entry) => entry.duplicate === undefined)).toBe(true);
    form.append("https://files.example/more.iso");
    await settle();
    expect(asked[MAX_REFUSED_RETRIES + 1]?.params.inputs).toEqual(["https://files.example/more.iso"]);
  });

  it("is answered for the rest when the row is refused and the others are fresh", async () => {
    const { asked, form } = open(3);
    await settle();

    asked[0]?.refuse(refusalAt("inputs[1]"));
    await settle();
    asked[1]?.answer([fresh, existing("j9")]);
    await settle();

    expect(form.row(link(2))?.duplicate?.of.id).toBe("j9");
  });
});
