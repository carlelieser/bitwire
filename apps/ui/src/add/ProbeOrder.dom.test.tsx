// The add dialog probes the rows a person can see first: those drawn in the
// list and the selected one go before the rest of a paste, after a probe the
// person asked for, and a row scrolled away goes back to its place in the
// list (FEATURES §5 "Add dialog", "Probing many rows").

import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { OVERSCAN } from "../components/listWindow";
import { EngineApi } from "../engine/rpc.gen";
import { settleReads } from "../testing/user";
import { EntryList } from "./EntryList";
import { type AddForm, createAddForm } from "./form";
import { ROW_ESTIMATE } from "./entryWindow";

/** Rows of the first two tests: several windows' worth, which orders probes as 10,000 would. */
const ROWS = 400;
const LIST_HEIGHT = 240;
const link = (index: number) => `https://files.example/f${index}.zip`;
/** Where the third test scrolls to, as a share of the list. */
const SCROLL_STOPS = [0.25, 0.5, 0.75, 1];
const indexOf = (input: string) => Number(/f(\d+)\.zip$/.exec(input)?.[1]);

/** The add dialog's list over an engine whose probes answer only when the test says so, noting what the list tells the probes about. */
async function open(rows = ROWS) {
  const sent: string[] = [];
  const out: (() => void)[] = [];
  const api = new EngineApi({
    call: (method, params) =>
      new Promise((resolve) => {
        if (method !== "job.probe") {
          return;
        }
        sent.push((params as { input: string }).input);
        out.push(() => resolve({ hasRanges: true, size: 1 }));
      }),
  });
  const told: (readonly string[])[] = [];
  let form: AddForm | undefined;
  render(() => {
    form = createAddForm(api, Array.from({ length: rows }, (_, index) => link(index)).join("\n"));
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

/** The rows a 240 px list of 37 px rows draws at the most: those in view, 8 beyond each edge (the selected row is one of them or one more). */
const DRAWN_AT_MOST = Math.ceil(LIST_HEIGHT / ROW_ESTIMATE) + 2 * OVERSCAN;

const drawnRows = () => new Set([...document.querySelectorAll("[role=listitem]")].map((row) => link(Number(row.getAttribute("aria-posinset")) - 1)));

describe("the order of the add dialog's probes", () => {
  it("sends a row scrolled into view next, and lets a row scrolled away wait its turn again", async () => {
    const { sent, answerOne, scrollTo } = await open();
    expect(sent).toEqual([link(0), link(1)]);

    scrollTo(200);
    await answerOne();
    expect(drawnRows().has(sent.at(-1) as string)).toBe(true);
    expect(indexOf(sent.at(-1) as string)).toBeGreaterThan(190);

    scrollTo(350);
    await answerOne();
    expect(indexOf(sent.at(-1) as string)).toBeGreaterThan(340);
  });

  it("sends the selected row next, after a row the person asked to probe again", async () => {
    const { form, sent, answerOne } = await open();

    form.select(link(300));
    form.retry(link(0));
    await answerOne();
    await answerOne();

    expect(sent).toEqual([link(0), link(1), link(0), link(300)]);
  });

  it.each([200, 2_000])("tells the probes only the rows drawn as the list scrolls through %i rows, the most it names being the window's rows and the selected one", async (rows) => {
    const { told, scrollTo } = await open(rows);
    let most = 0;

    for (const stop of SCROLL_STOPS) {
      told.length = 0;
      scrollTo(Math.floor((rows - 1) * stop));
      const drawn = drawnRows();
      expect(told.at(-1)?.every((input) => drawn.has(input))).toBe(true);
      most = Math.max(most, ...told.map((inputs) => inputs.length));
    }

    expect(most).toBe(DRAWN_AT_MOST);
  });
});
