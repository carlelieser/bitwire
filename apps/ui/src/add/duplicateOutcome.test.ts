import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { away, existing, fresh, gatedEngine, openForm, refusal, refusalAt } from "../testing/duplicateEngine";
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

  it("take the alert and one timer when one was refused and the other found the engine away", async () => {
    const { form, asked, scheduler } = await twoOut();

    asked[0]?.refuse(away());
    asked[1]?.refuse(refusal());
    await settle();

    expect(form.duplicates.isRefused()).toBe(true);
    expect(scheduler.pending).toBe(1);
    expect(asked).toHaveLength(2);
  });

  it("take the alert away at once when the engine goes away after a refusal, and not 30 s later", async () => {
    const { form, asked, scheduler } = open(LINK);
    await settle();
    asked[0]?.refuse(refusal());
    await settle();
    expect(form.duplicates.isRefused()).toBe(true);

    scheduler.advance(1000);
    asked[1]?.refuse(away());
    await settle();

    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
  });
});

describe("a check still out when the dialog closes", () => {
  it.each([
    ["refused", (call: { refuse: (error: Error) => void }) => call.refuse(refusal())],
    ["found the engine away", (call: { refuse: (error: Error) => void }) => call.refuse(away())],
  ])("starts nothing when it is %s", async (_name, end) => {
    const { asked, scheduler, dispose } = open(LINK);
    await settle();

    dispose();
    end(asked[0] as { refuse: (error: Error) => void });
    await settle();
    expect(scheduler.pending).toBe(0);
    scheduler.advance(120_000);
    await settle();

    expect(scheduler.pending).toBe(0);
    expect(asked).toHaveLength(1);
  });

  it("touches no row and starts nothing when it answers", async () => {
    const { form, asked, scheduler, dispose } = open(LINK);
    await settle();

    dispose();
    asked[0]?.answer([existing("j1")]);
    await settle();
    scheduler.advance(120_000);

    expect(form.row(LINK)?.duplicate).toBeUndefined();
    expect(asked).toHaveLength(1);
  });

  it("starts nothing when one of two refused checks ends after the close", async () => {
    const { asked, scheduler, dispose } = await twoOut();

    asked[0]?.refuse(refusal());
    await settle();
    dispose();
    asked[1]?.refuse(refusal());
    await settle();
    expect(scheduler.pending).toBe(0);
    scheduler.advance(120_000);

    expect(asked).toHaveLength(2);
    expect(scheduler.pending).toBe(0);
  });
});

describe("a check still out while the add is sent", () => {
  it("sets no timer and asks nothing when it is refused, however many are out", async () => {
    const { form, asked, scheduler } = await twoOut();

    form.duplicates.pause();
    asked[0]?.refuse(refusal());
    await settle();
    asked[1]?.refuse(refusal());
    await settle();
    expect(scheduler.pending).toBe(0);
    scheduler.advance(120_000);

    expect(asked).toHaveLength(2);
    expect(scheduler.pending).toBe(0);
  });

  it("asks nothing when the older of two checks fails after the newer one answered", async () => {
    const { form, asked, scheduler } = await twoOut();

    form.duplicates.pause();
    asked[1]?.answer([fresh]);
    await settle();
    asked[0]?.refuse(refusal());
    await settle();
    scheduler.advance(120_000);

    expect(asked).toHaveLength(2);
  });

  it("asks again at once when the add did not go through", async () => {
    const { form, asked } = await twoOut();
    form.duplicates.pause();
    asked[0]?.refuse(refusal());
    asked[1]?.refuse(refusal());
    await settle();

    form.duplicates.resume();

    expect(asked).toHaveLength(3);
    expect(asked[2]?.params.inputs).toEqual([LINK, OTHER]);
  });
});

describe("a check of more than 500 rows, when its first call ends", () => {
  const links = Array.from({ length: MAX_DUPLICATE_ROWS + 1 }, (_, index) => `https://files.example/f${index}.iso`);
  const answers = links.slice(0, MAX_DUPLICATE_ROWS).map(() => fresh);

  it("asks no second call after the dialog closed", async () => {
    const { asked, dispose } = open(links.join("\n"));
    await settle();

    dispose();
    asked[0]?.answer(answers);
    await settle();

    expect(asked).toHaveLength(1);
  });

  it("asks no second call while the add is sent, and asks it when the add did not go through", async () => {
    const { form, asked } = open(links.join("\n"));
    await settle();

    form.duplicates.pause();
    asked[0]?.answer(answers);
    await settle();
    expect(asked).toHaveLength(1);

    form.duplicates.resume();
    expect(asked).toHaveLength(2);
    expect(asked[1]?.params.inputs).toEqual([links[MAX_DUPLICATE_ROWS]]);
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
