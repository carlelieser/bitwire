import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { existing, fresh, gatedEngine, openForm, refusal, refusalAt } from "../testing/duplicateEngine";
import { MAX_DUPLICATE_ROWS } from "./duplicateAsk";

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

describe("a check still out when the dialog closes", () => {
  it("starts nothing when it is refused", async () => {
    const { asked, scheduler, dispose } = open(LINK);
    await settle();

    dispose();
    asked[0]?.refuse(refusal());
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

describe("a check the engine refuses for one link, when the dialog closes or the add is sent", () => {
  const links = Array.from({ length: 6 }, (_, index) => `https://files.example/f${index}.iso`);

  it("asks no call again after the dialog closed, however long it waits", async () => {
    const { asked, scheduler, dispose } = open(links.join("\n"));
    await settle();

    dispose();
    asked[0]?.refuse(refusalAt("inputs[0]"));
    await settle();
    scheduler.advance(120_000);
    await settle();

    expect(asked).toHaveLength(1);
  });

  it("asks no call again while the add is sent, and asks the rest when the add did not go through", async () => {
    const { form, asked } = open(links.join("\n"));
    await settle();

    form.duplicates.pause();
    asked[0]?.refuse(refusalAt("inputs[0]"));
    await settle();
    expect(asked).toHaveLength(1);

    form.duplicates.resume();
    expect(asked).toHaveLength(2);
    expect(asked[1]?.params.inputs).toEqual(links.slice(1));
  });
});
