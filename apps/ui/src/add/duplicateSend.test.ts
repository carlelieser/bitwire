// The add's own wiring to the duplicate check, through the form's `send`: the
// pause while its calls are out, the jobs it made, and the check going on when
// it did not go through.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { existing, fresh, gatedEngine, openForm, refusal } from "../testing/duplicateEngine";

const LINK = "https://files.example/a.iso";
const OTHER = "https://files.example/b.iso";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const settle = () => vi.advanceTimersByTimeAsync(0);

async function sending(text: string) {
  const engine = gatedEngine();
  const opened = openForm(engine.api, text);
  await settle();
  const send = opened.form.send(false, async () => undefined);
  await settle();
  return { ...engine, ...opened, send };
}

describe("a check refused while the add is out", () => {
  it("sets no timer, and the refused add asks again at once", async () => {
    const { asked, adds, scheduler, send } = await sending(LINK);

    asked[0]?.refuse(refusal());
    await settle();
    expect(scheduler.pending).toBe(0);
    scheduler.advance(120_000);
    expect(asked).toHaveLength(1);

    adds[0]?.refuse(refusal());
    await send;
    expect(asked).toHaveLength(2);
  });

  it("asks nothing for a row that changes while the add is out", async () => {
    const { form, asked, scheduler } = await sending(LINK);

    form.append(OTHER);
    await settle();

    expect(asked).toHaveLength(1);
    expect(scheduler.pending).toBe(0);
  });
});

describe("an add still out when the dialog closes", () => {
  it("asks nothing when it is refused, and sets no timer", async () => {
    const { asked, adds, scheduler, dispose, send } = await sending(LINK);

    dispose();
    adds[0]?.refuse(refusal());
    await send;
    expect(scheduler.pending).toBe(0);
    scheduler.advance(120_000);

    expect(asked).toHaveLength(1);
    expect(scheduler.pending).toBe(0);
  });
});

describe("the jobs an add made", () => {
  it("are never a row's duplicate when a check names one after the add went through", async () => {
    const { form, asked, adds, send } = await sending(LINK);

    adds[0]?.made(["new-1"]);
    await send;
    asked[0]?.answer([existing("new-1")]);
    await settle();

    expect(form.row(LINK)?.duplicate).toBeUndefined();
  });

  it("are never a leftover row's duplicate when the add failed after some calls went through", async () => {
    const engine = gatedEngine();
    const { form } = openForm(engine.api, `${LINK}\n${OTHER}`, { maxRows: 1, maxBytes: 1_000_000, maxIds: 1000 });
    await settle();

    const send = form.send(false, async () => undefined);
    await settle();
    engine.adds[0]?.made(["new-1"]);
    await settle();
    engine.adds[1]?.refuse(refusal());
    await send;
    expect(form.order()).toEqual([OTHER]);
    engine.asked[0]?.answer([fresh, existing("new-1")]);
    await settle();

    expect(form.row(OTHER)?.duplicate).toBeUndefined();
  });
});
