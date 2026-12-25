// The duplicate check when the engine connection is replaced while an ask is
// out: the window may hear of the new connection before the old ask fails,
// or after (#373).

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LinkError } from "../engine/errors";
import { closedOn, existing, gatedEngine, openForm, refusal } from "../testing/duplicateEngine";

const LINK = "https://files.example/a.iso";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const settle = () => vi.advanceTimersByTimeAsync(0);

async function askedOnce() {
  const engine = gatedEngine();
  const opened = { ...engine, ...openForm(engine.api, LINK) };
  await settle();
  return opened;
}

describe("a duplicate check out when the engine connection is replaced", () => {
  it("asks the row again on the engine's return, before the old ask fails, and not again when it fails", async () => {
    const { form, asked, heard } = await askedOnce();

    heard.reconnect();
    asked[0]?.refuse(closedOn(1, true));
    await settle();
    expect(asked).toHaveLength(2);
    asked[1]?.answer([existing("j1")]);
    await settle();

    expect(form.row(LINK)?.duplicate?.of.id).toBe("j1");
    expect(form.duplicates.isRefused()).toBe(false);
    expect(asked).toHaveLength(2);
  });

  it("asks the row again on the engine's return after the old ask failed, and the row ends up checked", async () => {
    const { form, asked, heard } = await askedOnce();

    asked[0]?.refuse(closedOn(1, false));
    await settle();
    expect(form.duplicates.isRefused()).toBe(false);
    heard.reconnect();
    asked[1]?.answer([existing("j1")]);
    await settle();

    expect(form.row(LINK)?.duplicate?.of.id).toBe("j1");
    expect(form.duplicates.isRefused()).toBe(false);
    expect(asked).toHaveLength(2);
  });

  it("asks nothing more, and shows no alert, when the old ask fails after the newer one answered", async () => {
    const { form, asked, heard, scheduler } = await askedOnce();

    heard.reconnect();
    asked[1]?.answer([existing("j1")]);
    await settle();
    asked[0]?.refuse(new LinkError({ kind: "badReply", cause: "early eof" }, { generation: 1, isStale: true }));
    await settle();

    expect(form.row(LINK)?.duplicate?.of.id).toBe("j1");
    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
    expect(asked).toHaveLength(2);
  });

  it("takes no failure of the old ask for a refusal while the newer one is out", async () => {
    const { form, asked, heard, scheduler } = await askedOnce();

    heard.reconnect();
    asked[0]?.refuse(new LinkError({ kind: "badReply", cause: "early eof" }, { generation: 1, isStale: true }));
    await settle();
    asked[1]?.refuse(closedOn(2, false));
    await settle();

    expect(asked).toHaveLength(2);
    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
  });

  it("keeps the newer ask's refusal and its retry when the old ask fails afterwards", async () => {
    const { form, asked, heard, scheduler } = await askedOnce();

    heard.reconnect();
    asked[1]?.refuse(refusal());
    await settle();
    asked[0]?.refuse(closedOn(1, true));
    await settle();

    expect(form.duplicates.isRefused()).toBe(true);
    expect(scheduler.pending).toBe(1);
    expect(asked).toHaveLength(2);
  });
});
