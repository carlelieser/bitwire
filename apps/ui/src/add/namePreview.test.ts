import { createRoot, createSignal } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import { EngineApi, type JobPreviewNamesParams, type NamePreview, type PreviewNamesResult } from "../engine/rpc.gen";
import { NAME_DELAY_MS, createNamePreview, previewOf } from "./namePreview";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const row = (name: string): JobPreviewNamesParams => ({ inputs: [{ input: "https://files.example/a.zip", name }] });
const saveAs = (name: string): NamePreview => ({ kind: "save_as", name, numbered: true });

/** An engine whose answers wait until the test lets each go, in any order. */
function gatedEngine() {
  const asked: JobPreviewNamesParams[] = [];
  const answers: ((result: PreviewNamesResult | Error) => void)[] = [];
  const api = new EngineApi({
    call: (_method, params) => {
      asked.push(params as JobPreviewNamesParams);
      return new Promise((resolve, reject) => answers.push((result) => (result instanceof Error ? reject(result) : resolve(result))));
    },
  });
  return { api, asked, answer: (index: number, name: NamePreview | Error) => answers[index]?.(name instanceof Error ? name : { names: [name] }) };
}

function watched(question: () => JobPreviewNamesParams | undefined, api: EngineApi, settings: () => unknown = () => undefined) {
  return createRoot((dispose) => ({ state: createNamePreview(api, question, settings), dispose }));
}

describe("the name preview", () => {
  it("asks once typing settles, not at every keystroke, and shows the answer for the row", async () => {
    const engine = gatedEngine();
    const [typed, setTyped] = createSignal("a");
    const { state, dispose } = watched(() => row(typed()), engine.api);
    setTyped("ab");
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS - 1);
    setTyped("abc");
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS - 1);
    expect(engine.asked).toEqual([]);

    await vi.advanceTimersByTimeAsync(1);
    engine.answer(0, saveAs("abc (1)"));
    await vi.advanceTimersByTimeAsync(0);

    expect(engine.asked).toEqual([row("abc")]);
    expect(previewOf(state(), "https://files.example/a.zip")).toEqual(saveAs("abc (1)"));
    dispose();
  });

  it("sends nothing while a question is out, then only the newest, and drops the answer to the older", async () => {
    const engine = gatedEngine();
    const [typed, setTyped] = createSignal("first");
    const { state, dispose } = watched(() => row(typed()), engine.api);
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS);
    setTyped("second");
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS);
    setTyped("third");
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS);
    expect(engine.asked).toEqual([row("first")]);

    engine.answer(0, saveAs("first (1)"));
    await vi.advanceTimersByTimeAsync(0);
    expect(state()).toEqual({ kind: "waiting" });
    expect(engine.asked).toEqual([row("first"), row("third")]);

    engine.answer(1, saveAs("third (1)"));
    await vi.advanceTimersByTimeAsync(0);
    expect(previewOf(state(), "https://files.example/a.zip")).toEqual(saveAs("third (1)"));
    dispose();
  });

  it("drops a waiting question the dialog has changed from, and shows nothing for a changed question until its answer", async () => {
    const engine = gatedEngine();
    const [typed, setTyped] = createSignal("first");
    const { state, dispose } = watched(() => row(typed()), engine.api);
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS);
    setTyped("second");
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS);
    setTyped("third");
    expect(state()).toEqual({ kind: "waiting" });

    engine.answer(0, saveAs("first (1)"));
    await vi.advanceTimersByTimeAsync(0);
    expect(engine.asked).toEqual([row("first")]);
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS);

    expect(engine.asked).toEqual([row("first"), row("third")]);
    expect(state()).toEqual({ kind: "waiting" });
    dispose();
  });

  it("says why when the engine cannot answer, and asks nothing for no question", async () => {
    const engine = gatedEngine();
    const [question, setQuestion] = createSignal<JobPreviewNamesParams | undefined>(row("a"));
    const { state, dispose } = watched(question, engine.api);
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS);
    engine.answer(0, new Error("the engine is not ready"));
    await vi.advanceTimersByTimeAsync(0);
    expect(state()).toMatchObject({ kind: "unavailable" });

    setQuestion(undefined);
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS);

    expect(engine.asked).toHaveLength(1);
    expect(state()).toEqual({ kind: "waiting" });
    dispose();
  });
});

describe("a superseded question", () => {
  it("shows no failure and leaves the rows waiting for the next answer", async () => {
    const engine = gatedEngine();
    const { state, dispose } = watched(() => row("a"), engine.api);
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS);
    const superseded = new EngineError({ code: 1502, message: "a newer preview replaced this one", data: { kind: "superseded" } });

    engine.answer(0, superseded);
    await vi.advanceTimersByTimeAsync(0);

    expect(state()).toEqual({ kind: "waiting" });
    dispose();
  });
});

describe("the name preview and the settings", () => {
  it("asks again when a setting changes, though the question is the same", async () => {
    const engine = gatedEngine();
    const [settings, setSettings] = createSignal({});
    const { dispose } = watched(() => row("a"), engine.api, settings);
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS);
    engine.answer(0, saveAs("a (1)"));
    await vi.advanceTimersByTimeAsync(0);

    setSettings({});
    await vi.advanceTimersByTimeAsync(NAME_DELAY_MS);

    expect(engine.asked).toEqual([row("a"), row("a")]);
    dispose();
  });
});
