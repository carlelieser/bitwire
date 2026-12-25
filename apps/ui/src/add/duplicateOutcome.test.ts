import { createEffect, createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { away, fresh, gatedEngine, openForm, refusal, refusalAt } from "../testing/duplicateEngine";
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

/** Two checks out at once: one for LINK, one for OTHER. */
async function twoOut() {
  const opened = open(LINK);
  await settle();
  opened.form.append(OTHER);
  await settle();
  expect(opened.asked).toHaveLength(2);
  return opened;
}

describe("two checks in flight that both fail", () => {
  it.each([
    ["in order", [0, 1]],
    ["in reverse order", [1, 0]],
  ])("settle once, %s: one alert, one timer, and no call until it fires", async (_name, order) => {
    const { form, asked, scheduler } = await twoOut();

    for (const call of order) {
      asked[call]?.refuse(refusal());
      await settle();
      if (call === order[0]) {
        expect(form.duplicates.isRefused()).toBe(false);
        expect(scheduler.pending).toBe(0);
        expect(asked).toHaveLength(2);
      }
    }

    expect(form.duplicates.isRefused()).toBe(true);
    expect(scheduler.pending).toBe(1);
    expect(asked).toHaveLength(2);
    scheduler.advance(999);
    expect(asked).toHaveLength(2);
    scheduler.advance(1);
    expect(asked).toHaveLength(3);
    expect(asked[2]?.params.inputs).toEqual([LINK, OTHER]);
  });

  it("make no call at all when the engine went away, until it returns", async () => {
    const { form, asked, scheduler, heard } = await twoOut();

    asked[0]?.refuse(away());
    await settle();
    asked[1]?.refuse(away());
    await settle();
    scheduler.advance(120_000);
    await settle();

    expect(asked).toHaveLength(2);
    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
    heard.say("events.resync");
    expect(asked).toHaveLength(3);
  });

  it.each([
    ["away first", [0, 1]],
    ["refused first", [1, 0]],
  ])("take the alert and one timer when one was refused and the other found the engine away: %s", async (_name, order) => {
    const { form, asked, scheduler } = await twoOut();

    for (const call of order) {
      asked[call]?.refuse(call === 0 ? away() : refusal());
      await settle();
    }

    expect(form.duplicates.isRefused()).toBe(true);
    expect(scheduler.pending).toBe(1);
    expect(asked).toHaveLength(2);
  });

  it("is shown no more when the engine goes away while the retry waits 30 s, and its timer goes", async () => {
    const { form, asked, scheduler, heard } = open(LINK);
    await settle();
    for (const wait of [1000, 2000, 4000, 8000, 16000]) {
      asked[asked.length - 1]?.refuse(refusal());
      await settle();
      scheduler.advance(wait);
    }
    asked[asked.length - 1]?.refuse(refusal());
    await settle();
    expect(form.duplicates.isRefused()).toBe(true);
    expect(scheduler.pending).toBe(1);
    const calls = asked.length;

    heard.change({ kind: "stopped" });

    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
    scheduler.advance(120_000);
    expect(asked).toHaveLength(calls);
    heard.say("events.resync");
    expect(asked).toHaveLength(calls + 1);
  });

  it("is not touched by the engine connecting", async () => {
    const { form, asked, scheduler, heard } = open(LINK);
    await settle();
    asked[0]?.refuse(refusal());
    await settle();

    heard.change({ kind: "connected", info: { engine: "x", apiVersion: 1, dataDir: "/", methods: [], generation: 1 } });

    expect(form.duplicates.isRefused()).toBe(true);
    expect(scheduler.pending).toBe(1);
  });
});

describe("a refusal and the rows it concerned", () => {
  it("raises no alert when a newer check answered every row meanwhile", async () => {
    const { form, asked, scheduler } = await twoOut();

    asked[0]?.refuse(refusal());
    await settle();
    form.append("https://files.example/c.iso");
    await settle();
    asked[1]?.answer([fresh]);
    await settle();
    asked[2]?.answer([fresh, fresh]);
    await settle();

    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
    expect(asked).toHaveLength(3);
  });

  it("raises no alert for a row that was deleted meanwhile", async () => {
    const { form, asked, scheduler } = await twoOut();

    asked[0]?.refuse(refusal());
    await settle();
    form.edit(OTHER);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    asked[1]?.answer([fresh]);
    await settle();

    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
    expect(asked).toHaveLength(2);
  });

  it("keeps the alert, without raising it again, when a row change brings no new link while a retry is out", async () => {
    const { form, asked, scheduler } = open(`${LINK}\n${OTHER}`);
    await settle();
    asked[0]?.refuse(refusal());
    await settle();
    expect(form.duplicates.isRefused()).toBe(true);
    scheduler.advance(1000);
    expect(asked).toHaveLength(2);
    const seen: boolean[] = [];
    const stop = createRoot((dispose) => (createEffect(() => seen.push(form.duplicates.isRefused())), dispose));

    form.edit(LINK);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);

    expect(seen).toEqual([true]);
    stop();
  });

  it("does not ask again, on the timer, the links one call of a check gave up on", async () => {
    const links = Array.from({ length: MAX_DUPLICATE_ROWS + 1 }, (_, index) => `https://files.example/f${index}.iso`);
    const { asked, scheduler } = open(links.join("\n"));
    await settle();
    for (const call of [0, 1, 2, 3]) {
      asked[call]?.refuse(refusalAt("inputs[0]"));
      await settle();
    }
    asked[4]?.refuse(refusal());
    await settle();
    expect(asked[4]?.params.inputs).toEqual([links[MAX_DUPLICATE_ROWS]]);
    expect(scheduler.pending).toBe(1);

    scheduler.advance(1000);

    expect(asked).toHaveLength(6);
    expect(asked[5]?.params.inputs).toEqual([links[MAX_DUPLICATE_ROWS]]);
  });
});

describe("the alert and its rows", () => {
  it("goes with the refused row, and the timer with it", async () => {
    const { form, asked, scheduler } = open(LINK);
    await settle();
    asked[0]?.answer([fresh]);
    await settle();
    form.append(OTHER);
    await settle();
    asked[1]?.refuse(refusal());
    await settle();
    expect(form.duplicates.isRefused()).toBe(true);
    expect(scheduler.pending).toBe(1);

    form.edit(LINK);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);

    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
    expect(asked).toHaveLength(2);
  });

  it("goes when no rows are left", async () => {
    const { form, asked, scheduler } = open(LINK);
    await settle();
    asked[0]?.refuse(refusal());
    await settle();

    form.edit("");
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);

    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
  });
});

describe("the retries a refused row costs", () => {
  const links = Array.from({ length: 6 }, (_, index) => `https://files.example/f${index}.iso`);

  async function capped() {
    const opened = open(links.join("\n"));
    await settle();
    for (const call of [0, 1, 2, 3]) {
      opened.asked[call]?.refuse(refusalAt("inputs[0]"));
      await settle();
    }
    return opened;
  }

  it("leave the alert up after the third, with no timer and no fourth retry", async () => {
    const { form, asked, scheduler } = await capped();

    expect(asked).toHaveLength(4);
    expect(form.duplicates.isRefused()).toBe(true);
    expect(scheduler.pending).toBe(0);
    scheduler.advance(120_000);
    await settle();
    expect(asked).toHaveLength(4);
    expect(form.duplicates.isRefused()).toBe(true);
  });

  it("ask the rows left over again at once when the rows change, and an answer takes the alert away", async () => {
    const { form, asked } = await capped();

    form.append("https://files.example/more.iso");
    await settle();
    expect(asked).toHaveLength(5);
    expect(asked[4]?.params.inputs).toHaveLength(3);
    asked[4]?.answer([fresh, fresh, fresh]);
    await settle();

    expect(form.duplicates.isRefused()).toBe(false);
  });

  it("ask the rows left over again at once when the engine returns", async () => {
    const { form, asked, heard } = await capped();

    heard.say("events.resync");
    expect(asked).toHaveLength(5);
    expect(asked[4]?.params.inputs).toEqual([links[4], links[5]]);
    asked[4]?.answer([fresh, fresh]);
    await settle();

    expect(form.duplicates.isRefused()).toBe(false);
  });

  it("lose the alert with the rows left over, and the rows the engine refused do not keep it", async () => {
    const { form, scheduler } = await capped();

    form.edit(links[0] as string);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);

    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
  });
});
