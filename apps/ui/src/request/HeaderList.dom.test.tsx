import { render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { person, settle } from "../testing/user";
import { HeaderList } from "./HeaderList";
import type { HeaderRow } from "./model";
import type { FieldRefusal } from "./refusal";

function open(initial: HeaderRow[], refusal?: FieldRefusal) {
  const user = person();
  const [rows, setRows] = createSignal(initial);
  render(() => <HeaderList rows={rows()} refusal={refusal} onChange={setRows} />);
  return { user, rows };
}

const name = (number: number) => screen.getByLabelText(`Header ${number} name`);
const addButton = () => screen.getByRole("button", { name: "Add header" });

describe("header list by keyboard", () => {
  it("tabs through each row's name, value, show button and remove button, then Add header", async () => {
    const { user } = open([{ name: "A", value: "1" }, { name: "B", value: "2" }]);
    const visited: string[] = [];

    await user.tab();
    for (let stop = 0; stop < 8; stop += 1) {
      visited.push(document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent ?? "");
      await user.tab();
    }

    expect(visited).toEqual([
      "Header 1 name", "Header 1 value", "Show header 1 value", "Remove header 1",
      "Header 2 name", "Header 2 value", "Show header 2 value", "Remove header 2",
    ]);
    expect(document.activeElement).toBe(addButton());
  });

  it("moves focus to the new row's name when Enter presses Add header", async () => {
    const { user, rows } = open([{ name: "A", value: "1" }]);
    addButton().focus();

    await user.keyboard("{Enter}");
    settle();

    expect(rows()).toHaveLength(2);
    expect(document.activeElement).toBe(name(2));
  });

  it("moves focus to Add header when the only row is removed", async () => {
    const { user, rows } = open([{ name: "A", value: "1" }]);
    screen.getByRole("button", { name: "Remove header 1" }).focus();

    await user.keyboard("{Enter}");
    settle();

    expect(rows()).toEqual([]);
    expect(document.activeElement).toBe(addButton());
  });

  it("moves focus to the row that took the place of a removed one, else the one before", async () => {
    const { user } = open([{ name: "A", value: "1" }, { name: "B", value: "2" }, { name: "C", value: "3" }]);
    screen.getByRole("button", { name: "Remove header 2" }).focus();
    await user.keyboard("{Enter}");
    settle();
    expect(document.activeElement).toBe(name(2));
    expect((name(2) as HTMLInputElement).value).toBe("C");

    screen.getByRole("button", { name: "Remove header 2" }).focus();
    await user.keyboard("{Enter}");
    settle();
    expect(document.activeElement).toBe(name(1));
  });
});

describe("header list refusals", () => {
  it("marks the refused row's name and says why under that row only", () => {
    open([{ name: "A", value: "1" }, { name: "Host", value: "2" }], { text: "Header 2's name can't be used.", header: { row: 1, part: "name" } });

    expect(name(2).getAttribute("aria-invalid")).toBe("true");
    expect(name(2).getAttribute("aria-describedby")).toBe(screen.getByText("Header 2's name can't be used.").id);
    expect(name(1).getAttribute("aria-invalid")).toBe("false");
    expect(screen.getByLabelText("Header 2 value").getAttribute("aria-invalid")).toBe("false");
    expect(screen.getByText("Header 2's name can't be used.").closest(".request-header")).toBe(name(2).closest(".request-header"));
  });

  it("marks the refused row's value and not its name when the refusal names the value", () => {
    open([{ name: "A", value: "1" }, { name: "B", value: "bad" }], { text: "Header 2's value can't be used.", header: { row: 1, part: "value" } });

    const value = screen.getByLabelText("Header 2 value");
    expect(value.getAttribute("aria-invalid")).toBe("true");
    expect(value.getAttribute("aria-describedby")).toBe(screen.getByText("Header 2's value can't be used.").id);
    expect(name(2).getAttribute("aria-invalid")).toBe("false");
    expect(name(2).getAttribute("aria-describedby")).toBeNull();
    expect(screen.getByLabelText("Header 1 value").getAttribute("aria-invalid")).toBe("false");
  });

  it("marks both cells of a row the refusal names without a part", () => {
    open([{ name: "A", value: "1" }, { name: "B", value: "2" }], { text: "Header 2 can't be used.", header: { row: 1 } });

    expect([name(2), screen.getByLabelText("Header 2 value")].map((cell) => cell.getAttribute("aria-invalid"))).toEqual(["true", "true"]);
    expect(name(1).getAttribute("aria-invalid")).toBe("false");
  });
});
