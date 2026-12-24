// The add dialog's list draws only the rows in view, however many there are,
// and the keyboard still reaches every row (FEATURES §5 "Add dialog").

import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { EntryList } from "./EntryList";
import { type AddForm, createAddForm } from "./form";

/** The list's height, its CSS max height, which jsdom does not lay out. */
const LIST_HEIGHT = 240;
/** Rows in a 240 px list of 37 px rows, and 8 beyond its lower edge. */
const DRAWN = 7 + 8;

/** Rows of the long list: several windows' worth, which says the same as 10,000 would. */
const MANY = 400;
const LAST = String(MANY);

const links = (count: number) => Array.from({ length: count }, (_, index) => `https://files.example/f${index}-small.zip`).join("\n");

async function open(count: number) {
  const { api } = await fakeApi("all");
  let form: AddForm | undefined;
  render(() => {
    form = createAddForm(api, links(count), { findJob: () => undefined });
    return <EntryList form={form} sizeBase={1000} />;
  });
  Object.defineProperty(screen.getByRole("list"), "clientHeight", { configurable: true, value: LIST_HEIGHT });
  await settleReads();
  return form as AddForm;
}

const rows = () => screen.getAllByRole("listitem");
const focusedRow = () => document.activeElement?.closest("[role=listitem]");
const place = (row: Element | null | undefined) => [row?.getAttribute("aria-posinset"), row?.getAttribute("aria-setsize")];
const tabbable = () => screen.getAllByRole("checkbox").filter((box) => box.tabIndex === 0);

describe("the add dialog's list of many rows", () => {
  it("draws as many rows for 400 links as for 100, each with its place in the whole list", async () => {
    await open(100);
    const few = rows().length;
    document.body.innerHTML = "";

    await open(MANY);

    expect(rows()).toHaveLength(DRAWN);
    expect(few).toBe(DRAWN);
    expect(place(rows()[0])).toEqual(["1", LAST]);
    expect(place(rows()[DRAWN - 1])).toEqual([String(DRAWN), LAST]);
  });

  it("lets Tab reach one row, and the keys move to any row, drawing it", async () => {
    const form = await open(MANY);
    const user = person();
    expect(tabbable()).toHaveLength(1);

    await user.tab();
    expect(place(focusedRow())).toEqual(["1", LAST]);
    await user.keyboard("{End}");
    expect(place(focusedRow())).toEqual([LAST, LAST]);
    expect(form.selected()?.input).toBe("https://files.example/f399-small.zip");
    await user.keyboard("{ArrowUp}");
    expect(place(focusedRow())).toEqual([String(MANY - 1), LAST]);
    await user.keyboard("{PageUp}");
    expect(place(focusedRow())).toEqual([String(MANY - 7), LAST]);
    await user.keyboard("{Home}{ArrowDown}");
    expect(place(focusedRow())).toEqual(["2", LAST]);
    expect(tabbable()).toHaveLength(1);
    expect(rows().length).toBeLessThanOrEqual(DRAWN + 8);
  });

  it("selects the row the arrows reach after Tab, up as well as down", async () => {
    const form = await open(3);
    const user = person();

    await user.tab();
    await user.keyboard("{ArrowDown}{ArrowDown}{ArrowUp}");

    expect(place(focusedRow())).toEqual(["2", "3"]);
    expect(form.selected()?.input).toBe("https://files.example/f1-small.zip");
    expect(focusedRow()?.getAttribute("aria-current")).toBe("true");
  });

  it("toggles the focused row with Space", async () => {
    const form = await open(MANY);
    const user = person();
    await user.tab();
    await user.keyboard("{End}");

    await user.keyboard(" ");

    expect(form.row("https://files.example/f399-small.zip")?.isChecked).toBe(false);
  });

  it("keeps the focused row drawn when the list scrolls away from it", async () => {
    await open(MANY);
    const user = person();
    await user.tab();
    const list = screen.getByRole("list");

    list.scrollTop = 37 * 200;
    fireEvent.scroll(list);

    expect(place(focusedRow())).toEqual(["1", LAST]);
    expect(rows().some((row) => place(row)[0] === "201")).toBe(true);
  });
});
