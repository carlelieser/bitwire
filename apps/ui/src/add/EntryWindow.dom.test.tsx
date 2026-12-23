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

const links = (count: number) => Array.from({ length: count }, (_, index) => `https://files.example/f${index}-small.zip`).join("\n");

async function open(count: number) {
  const { api } = await fakeApi("all");
  let form: AddForm | undefined;
  render(() => {
    form = createAddForm(api, links(count), () => undefined);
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
  it("draws as many rows for 10,000 links as for 100, each with its place in the whole list", async () => {
    await open(100);
    const few = rows().length;
    document.body.innerHTML = "";

    await open(10_000);

    expect(rows()).toHaveLength(DRAWN);
    expect(few).toBe(DRAWN);
    expect(place(rows()[0])).toEqual(["1", "10000"]);
    expect(place(rows()[DRAWN - 1])).toEqual([String(DRAWN), "10000"]);
  });

  it("lets Tab reach one row, and the keys move to any row, drawing it", async () => {
    const form = await open(10_000);
    const user = person();
    expect(tabbable()).toHaveLength(1);

    await user.tab();
    expect(place(focusedRow())).toEqual(["1", "10000"]);
    await user.keyboard("{End}");
    expect(place(focusedRow())).toEqual(["10000", "10000"]);
    expect(form.selected()?.input).toBe("https://files.example/f9999-small.zip");
    await user.keyboard("{ArrowUp}");
    expect(place(focusedRow())).toEqual(["9999", "10000"]);
    await user.keyboard("{PageUp}");
    expect(place(focusedRow())).toEqual(["9993", "10000"]);
    await user.keyboard("{Home}{ArrowDown}");
    expect(place(focusedRow())).toEqual(["2", "10000"]);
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
    const form = await open(10_000);
    const user = person();
    await user.tab();
    await user.keyboard("{End}");

    await user.keyboard(" ");

    expect(form.row("https://files.example/f9999-small.zip")?.isChecked).toBe(false);
  });

  it("keeps the focused row drawn when the list scrolls away from it", async () => {
    await open(10_000);
    const user = person();
    await user.tab();
    const list = screen.getByRole("list");

    list.scrollTop = 37 * 5000;
    fireEvent.scroll(list);

    expect(place(focusedRow())).toEqual(["1", "10000"]);
    expect(rows().some((row) => place(row)[0] === "5001")).toBe(true);
  });
});
