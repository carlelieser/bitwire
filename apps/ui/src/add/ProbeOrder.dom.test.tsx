// The add dialog probes the rows a person can see first: those drawn in the
// list and the selected one go before the rest of a paste, after a probe the
// person asked for, and a row scrolled away goes back to its place in the
// list (FEATURES §5 "Add dialog", "Probing many rows").

import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { settleReads } from "../testing/user";
import { EntryList } from "./EntryList";
import { type AddForm, createAddForm } from "./form";
import { ROW_ESTIMATE } from "./entryWindow";

const ROWS = 10_000;
const LIST_HEIGHT = 240;
const link = (index: number) => `https://files.example/f${index}.zip`;
/** Rows a scroll moves by: more than a page, less than what is drawn, so each step draws rows of its own and keeps some. */
const SCROLL_STEP = 16;
const indexOf = (input: string) => Number(/f(\d+)\.zip$/.exec(input)?.[1]);

/** The add dialog's list over an engine whose probes answer only when the test says so, noting what the list tells the probes about. */
async function open() {
  const sent: string[] = [];
  const out: (() => void)[] = [];
  const api = new EngineApi({
    call: (_method, params) =>
      new Promise((resolve) => {
        sent.push((params as { input: string }).input);
        out.push(() => resolve({ hasRanges: true, size: 1 }));
      }),
  });
  const told: (readonly string[])[] = [];
  let form: AddForm | undefined;
  render(() => {
    form = createAddForm(api, Array.from({ length: ROWS }, (_, index) => link(index)).join("\n"), () => undefined);
    const watched: AddForm = { ...form, showing: (inputs) => (told.push(inputs), form?.showing(inputs)) };
    return <EntryList form={watched} sizeBase={1000} />;
  });
  const list = screen.getByRole("list");
  Object.defineProperty(list, "clientHeight", { configurable: true, value: LIST_HEIGHT });
  await settleReads();
  /** The oldest probe out answers, and the next goes. */
  const answerOne = async () => {
    out.shift()?.();
    await settleReads();
  };
  const scrollTo = (row: number) => {
    list.scrollTop = row * ROW_ESTIMATE;
    fireEvent.scroll(list);
  };
  return { form: form as AddForm, sent, told, answerOne, scrollTo };
}

const drawnRows = () => new Set([...document.querySelectorAll("[role=listitem]")].map((row) => link(Number(row.getAttribute("aria-posinset")) - 1)));

describe("the order of the add dialog's probes", () => {
  it("sends a row scrolled into view next, and lets a row scrolled away wait its turn again", async () => {
    const { sent, answerOne, scrollTo } = await open();
    expect(sent).toEqual([link(0), link(1)]);

    scrollTo(5_000);
    await answerOne();
    expect(drawnRows().has(sent.at(-1) as string)).toBe(true);
    expect(indexOf(sent.at(-1) as string)).toBeGreaterThan(4_900);

    scrollTo(8_000);
    await answerOne();
    expect(indexOf(sent.at(-1) as string)).toBeGreaterThan(7_900);
  });

  it("sends the selected row next, after a row the person asked to probe again", async () => {
    const { form, sent, answerOne } = await open();

    form.select(link(7_000));
    form.retry(link(0));
    await answerOne();
    await answerOne();

    expect(sent).toEqual([link(0), link(1), link(0), link(7_000)]);
  });

  it("tells the probes only the rows drawn as the list scrolls through 10,000 rows", async () => {
    const { told, scrollTo } = await open();
    told.length = 0;

    let most = 0;
    for (let row = SCROLL_STEP; row < ROWS; row += SCROLL_STEP) {
      scrollTo(row);
      const drawn = drawnRows();
      expect(told.at(-1)?.every((input) => drawn.has(input))).toBe(true);
      most = Math.max(most, ...told.map((inputs) => inputs.length));
      told.length = 0;
    }

    expect(most).toBeLessThanOrEqual(LIST_HEIGHT / ROW_ESTIMATE + 1 + 2 * 8);
  });
});
