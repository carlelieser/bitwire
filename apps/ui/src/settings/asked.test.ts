import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { type Asked, createAsked } from "./asked";

/** A question the test answers by hand, and a window the test brings forward. */
function setup(over: { isAsking?: boolean } = {}) {
  const answers: Array<{ resolve: (value: string) => void; reject: (error: unknown) => void }> = [];
  const ask = () => new Promise<string>((resolve, reject) => void answers.push({ resolve, reject }));
  const forward = new Set<() => void>();
  const [isAsking, setAsking] = createSignal(over.isAsking ?? true);
  const { asked, dispose } = createRoot((stop) => ({
    asked: createAsked(ask, isAsking, (listener) => (forward.add(listener), () => void forward.delete(listener))),
    dispose: stop,
  }));
  const settle = () => new Promise((done) => setTimeout(done, 0));
  return { asked, answers, setAsking, forward: () => forward.forEach((listener) => listener()), forwardListeners: forward, settle, dispose };
}

const known = (value: string): Asked<string> => ({ kind: "known", value });

describe("what the system says", () => {
  it("is waiting until the answer comes, then known", async () => {
    const { asked, answers, settle } = setup();
    expect(asked()).toEqual({ kind: "waiting" });

    answers[0]?.resolve("granted");
    await settle();

    expect(asked()).toEqual(known("granted"));
  });

  it("is a failure of its own, with why, when the question fails", async () => {
    const { asked, answers, settle } = setup();

    answers[0]?.reject("Bitwire has no bundle.");
    await settle();

    expect(asked()).toEqual({ kind: "failed", reason: "Bitwire has no bundle." });
  });

  it("is asked again when the window comes forward, and shows the new answer", async () => {
    const { asked, answers, forward, settle } = setup();
    answers[0]?.resolve("unknown");
    await settle();

    forward();
    answers[1]?.resolve("denied");
    await settle();

    expect([answers.length, asked()]).toEqual([2, known("denied")]);
  });

  it("keeps only the latest answer when an older one comes late", async () => {
    const { asked, answers, forward, settle } = setup();
    forward();

    answers[1]?.resolve("denied");
    answers[0]?.resolve("granted");
    await settle();

    expect(asked()).toEqual(known("denied"));
  });

  it("asks nothing while it is not to ask, and asks once it is", async () => {
    const { asked, answers, setAsking, forward, settle } = setup({ isAsking: false });
    forward();
    expect([answers.length, asked().kind]).toEqual([0, "waiting"]);

    setAsking(true);
    answers[0]?.resolve("allowed");
    await settle();

    expect(asked()).toEqual(known("allowed"));
  });

  it("stops listening for the window when its owner goes", () => {
    const { forwardListeners, dispose } = setup();

    dispose();

    expect(forwardListeners.size).toBe(0);
  });
});
