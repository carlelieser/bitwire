// While rows keep Download disabled the add dialog says how many, and takes
// the person to the next of them however far outside the drawn rows it is
// (FEATURES §5 "Add dialog", "Messages").

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { EntryList } from "./EntryList";
import { type AddForm, createAddForm } from "./form";

/** Several windows' worth of rows, so the second problem row is outside the drawn ones. */
const ROWS = 400;
const link = (index: number) => `https://files.example/f${index}-small.zip`;

async function open() {
  const { api } = await fakeApi("all");
  let form: AddForm | undefined;
  render(() => {
    form = createAddForm(api, Array.from({ length: ROWS }, (_, index) => link(index)).join("\n"), { findJob: () => undefined });
    return <EntryList form={form} sizeBase={1000} />;
  });
  Object.defineProperty(screen.getByRole("list"), "clientHeight", { configurable: true, value: 240 });
  await settleReads();
  return form as AddForm;
}

const focusedPlace = () => document.activeElement?.closest("[role=listitem]")?.getAttribute("aria-posinset");

describe("rows that keep Download disabled", () => {
  it("are counted, and Show next moves focus to each in turn, drawing it", async () => {
    const form = await open();
    const user = person();
    expect(screen.queryByRole("alert")).toBeNull();

    form.setChecksum(link(20), "not a checksum");
    form.setChecksum(link(350), "not a checksum");
    await settleReads();
    expect(form.canSubmit()).toBe(false);
    expect(screen.getByRole("alert").textContent).toContain("2 rows need a change before Download.");
    expect(document.querySelector('[aria-posinset="351"]')).toBeNull();

    await user.click(screen.getByRole("button", { name: "Show next" }));
    expect(focusedPlace()).toBe("21");
    await user.click(screen.getByRole("button", { name: "Show next" }));
    expect(focusedPlace()).toBe("351");
    expect(form.selected()?.input).toBe(link(350));
    await user.click(screen.getByRole("button", { name: "Show next" }));
    expect(focusedPlace()).toBe("21");

    form.setChecksum(link(20), "");
    await settleReads();
    expect(screen.getByRole("alert").textContent).toContain("1 row needs a change before Download.");
  });
});
