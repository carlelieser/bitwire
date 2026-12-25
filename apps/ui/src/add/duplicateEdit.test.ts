import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { gatedEngine, openForm, refusal } from "../testing/duplicateEngine";
import { PROBE_DELAY_MS } from "./prober";

const LINK = "https://files.example/a.iso";
const OTHER = "https://files.example/b.iso";

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const settle = () => vi.advanceTimersByTimeAsync(0);

describe("an edit of the text while the duplicate check is refused", () => {
  it("does not ask at once when the rows stay as they were, but does when a row changes", async () => {
    const engine = gatedEngine();
    const { form, scheduler } = openForm(engine.api, LINK);
    await settle();
    engine.asked[0]?.refuse(refusal());
    await settle();

    form.edit(`${LINK} `);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    form.edit(LINK);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    expect(engine.asked).toHaveLength(1);
    expect(scheduler.pending).toBe(1);

    form.edit(`${LINK}\n${OTHER}`);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    expect(engine.asked).toHaveLength(2);
  });
});
