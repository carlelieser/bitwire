import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineError, LinkError } from "../engine/errors";
import { createLimitForm } from "./createLimitForm";

function formOf(apply: (bytesPerSecond: number) => Promise<void>, initial: number | null | undefined = undefined) {
  const [current, setCurrent] = createSignal(initial);
  const done: string[] = [];
  const form = createRoot(() => createLimitForm({ initial: current, apply, onDone: () => done.push("done") }));
  return { form, done, setCurrent };
}

const refusal = new EngineError({ code: 1104, message: "a speed limit of 5 bytes per second is outside 1KB to 100GB per second", data: { kind: "invalid_input" } });

describe("createLimitForm", () => {
  it("starts from the limit in effect once it is known", async () => {
    const { form, setCurrent } = formOf(async () => undefined);

    setCurrent(1_500_000);
    await Promise.resolve();

    expect([form.amount(), form.unit()]).toEqual(["1.5", "MB"]);
  });

  it("keeps what was typed when the limit in effect changes", async () => {
    const { form, setCurrent } = formOf(async () => undefined, 5_000_000);
    form.setAmount("7");

    setCurrent(2_000_000);
    await Promise.resolve();

    expect(form.amount()).toBe("7");
  });

  it("sets the typed rate, then is done", async () => {
    const rates: number[] = [];
    const { form, done } = formOf(async (rate) => void rates.push(rate));
    form.setAmount("500");
    form.setUnit("KB");

    await form.submit();

    expect([rates, done]).toEqual([[500_000], ["done"]]);
  });

  it("sets nothing for an empty or invalid entry", async () => {
    const rates: number[] = [];
    const { form, done } = formOf(async (rate) => void rates.push(rate));

    await form.submit();
    form.setAmount("fast");
    await form.submit();

    expect([rates, done, form.canSubmit()]).toEqual([[], [], false]);
  });

  it("gives the field the engine's refusal of the value, as sent", async () => {
    const { form, done } = formOf(async () => Promise.reject(refusal));
    form.setAmount("5");

    await form.submit();

    expect([form.refusal(), done]).toEqual([{ kind: "field", text: refusal.message }, []]);
  });

  it("gives the form any other failure", async () => {
    const { form } = formOf(async () => Promise.reject(new LinkError({ kind: "notConnected" })));
    form.setAmount("5");

    await form.submit();

    expect(form.refusal()).toEqual({ kind: "form", text: "Bitwire isn't connected to the engine." });
  });

  it("drops a refusal once the person edits", async () => {
    const { form } = formOf(async () => Promise.reject(refusal));
    form.setAmount("5");
    await form.submit();

    form.setAmount("6");

    expect(form.refusal()).toBeUndefined();
  });
});
