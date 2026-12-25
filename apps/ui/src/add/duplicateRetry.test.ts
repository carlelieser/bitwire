import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LinkError } from "../engine/errors";
import { away, existing, fresh, gatedEngine, openForm, refusal } from "../testing/duplicateEngine";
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

describe("a refused duplicate check", () => {
  it("shows the alert state and keeps Download available", async () => {
    const { form, asked } = open(LINK);
    await settle();

    asked[0]?.refuse(refusal());
    await settle();

    expect(form.duplicates.isRefused()).toBe(true);
    expect(form.canSubmit()).toBe(true);
  });

  it("is asked again after 1 s, then 2, 4, 8, 16 and 30 s, and 30 s again", async () => {
    const { asked, scheduler } = open(LINK);
    await settle();

    for (const wait of [1000, 2000, 4000, 8000, 16000, 30000, 30000]) {
      const before = asked.length;
      asked[before - 1]?.refuse(refusal());
      await settle();
      scheduler.advance(wait - 1);
      expect(asked).toHaveLength(before);
      scheduler.advance(1);
      expect(asked).toHaveLength(before + 1);
    }
  });

  it("clears the alert when a retry answers, stops the timer, and starts from 1 s at the next refusal", async () => {
    const { form, asked, scheduler } = open(LINK);
    await settle();
    asked[0]?.refuse(refusal());
    await settle();
    scheduler.advance(1000);
    asked[1]?.refuse(refusal());
    await settle();
    scheduler.advance(2000);

    asked[2]?.answer([fresh]);
    await settle();
    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);

    form.append(OTHER);
    await settle();
    asked[3]?.refuse(refusal());
    await settle();
    scheduler.advance(1000);
    expect(asked).toHaveLength(5);
  });

  it("asks at once when the rows change, and waits 1 s again after that", async () => {
    const { asked, scheduler, form } = open(LINK);
    await settle();
    asked[0]?.refuse(refusal());
    await settle();
    scheduler.advance(1000);
    asked[1]?.refuse(refusal());
    await settle();
    expect(scheduler.pending).toBe(1);

    form.append(OTHER);
    expect(asked).toHaveLength(3);
    expect(scheduler.pending).toBe(0);
    asked[2]?.refuse(refusal());
    await settle();
    scheduler.advance(999);
    expect(asked).toHaveLength(3);
    scheduler.advance(1);
    expect(asked).toHaveLength(4);
  });

  it("keeps the lines of the rows a failed ask did answer", async () => {
    const links = Array.from({ length: MAX_DUPLICATE_ROWS + 1 }, (_, index) => `https://files.example/f${index}.iso`);
    const { form, asked } = open(links.join("\n"));
    await settle();
    asked[0]?.answer(links.slice(0, MAX_DUPLICATE_ROWS).map((_, index) => (index === 0 ? existing("j1") : fresh)));
    await settle();

    asked[1]?.refuse(refusal());
    await settle();

    expect(form.duplicates.isRefused()).toBe(true);
    expect(form.row(links[0] as string)?.duplicate?.of.id).toBe("j1");
  });

  it("shows the alert for a row left without an answer when an older ask failed after a newer one answered", async () => {
    const { form, asked, scheduler } = open(LINK);
    await settle();
    form.append(OTHER);
    await settle();

    asked[1]?.answer([fresh]);
    await settle();
    expect(form.duplicates.isRefused()).toBe(false);
    asked[0]?.refuse(refusal());
    await settle();

    expect(form.duplicates.isRefused()).toBe(true);
    expect(asked).toHaveLength(2);
    expect(scheduler.pending).toBe(1);
  });

  it("does not free the link a newer ask holds when an older ask of the same link fails", async () => {
    const { form, asked, inputs } = open(LINK);
    await settle();
    form.edit(OTHER);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    form.edit(LINK);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    expect(inputs()).toEqual([[LINK], [OTHER], [LINK]]);

    asked[0]?.refuse(refusal());
    await settle();
    asked[1]?.answer([fresh]);
    asked[2]?.answer([existing("j2")]);
    await settle();
    form.append("https://files.example/c.iso");
    await settle();

    expect(inputs()[3]).toEqual(["https://files.example/c.iso"]);
    expect(form.row(LINK)?.duplicate?.of.id).toBe("j2");
  });

  it("stops retrying while the add is sent, and goes on when it did not go through", async () => {
    const { form, asked, scheduler } = open(LINK);
    await settle();
    asked[0]?.refuse(refusal());
    await settle();
    expect(scheduler.pending).toBe(1);

    form.duplicates.pause();
    expect(scheduler.pending).toBe(0);
    scheduler.advance(60_000);
    expect(asked).toHaveLength(1);

    form.duplicates.resume();
    expect(asked).toHaveLength(2);
  });

  it("sets no timer for a check that is refused while the add is sent, and asks nothing for a row that changes then", async () => {
    const { form, asked, scheduler } = open(LINK);
    await settle();

    form.duplicates.pause();
    asked[0]?.refuse(refusal());
    await settle();
    form.append(OTHER);
    await settle();

    expect(scheduler.pending).toBe(0);
    expect(asked).toHaveLength(1);
  });

  it("stops retrying when the dialog closes", async () => {
    const { asked, scheduler, dispose } = open(LINK);
    await settle();
    asked[0]?.refuse(refusal());
    await settle();

    dispose();

    expect(scheduler.pending).toBe(0);
  });
});

describe("a duplicate check while the engine is away", () => {
  it("shows no alert and no timer, and asks at once when the engine returns", async () => {
    const { form, asked, scheduler, heard } = open(LINK);
    await settle();

    asked[0]?.refuse(away());
    await settle();
    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);

    heard.say("events.resync");
    expect(asked).toHaveLength(2);
    asked[1]?.answer([existing("j1")]);
    await settle();
    expect(form.row(LINK)?.duplicate?.of.id).toBe("j1");
  });

  it("is the same when the engine's connection closed, not only when it was not connected", async () => {
    const { form, asked, scheduler } = open(LINK);
    await settle();

    asked[0]?.refuse(new LinkError({ kind: "closed", cause: "broken pipe" }));
    await settle();

    expect(form.duplicates.isRefused()).toBe(false);
    expect(scheduler.pending).toBe(0);
    expect(asked).toHaveLength(1);
  });

  it("is not asked again for another notification", async () => {
    const { asked, heard } = open(LINK);
    await settle();
    asked[0]?.refuse(away());
    await settle();

    heard.say("job.added");

    expect(asked).toHaveLength(1);
  });

  it("stops listening and watching when the dialog closes", async () => {
    const { dispose, heard } = open(LINK);
    await settle();
    // The check listens and watches; the probes listen for a new connection.
    expect(heard.count()).toBe(3);

    dispose();

    expect(heard.count()).toBe(0);
  });
});

describe("the add's own jobs", () => {
  it("are never a row's duplicate, whenever a check names them", async () => {
    const { form, asked } = open(LINK);
    await settle();

    form.duplicates.pause();
    form.duplicates.own(["new-id"]);
    asked[0]?.answer([existing("new-id")]);
    await settle();

    expect(form.row(LINK)?.duplicate).toBeUndefined();
  });

  it("do not hide the duplicate of another job", async () => {
    const { form, asked } = open(LINK);
    await settle();
    form.duplicates.own(["new-id"]);

    asked[0]?.answer([existing("other-id")]);
    await settle();

    expect(form.row(LINK)?.duplicate?.of.id).toBe("other-id");
  });
});

describe("the time of the first ask", () => {
  it("follows the parse's pause for what is typed", async () => {
    const { form, inputs } = open(LINK);
    await settle();
    form.edit(`${LINK}\n${OTHER}`);

    expect(inputs()).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    expect(inputs()).toEqual([[LINK], [OTHER]]);
  });
});
