// The add dialog's list is one stop for Tab however many rows have controls
// of their own, and Left and Right move among a row's controls (FEATURES §5
// "Add dialog", "Keyboard").

import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { EntryList } from "./EntryList";
import { type AddForm, createAddForm } from "./form";

const ROWS = 30;
const link = (index: number) => `https://files.example/f${index}-small.zip`;
const job = { id: "01JOB", state: "completed" } as unknown as JobView;

/** A list of 30 rows, each already in downloads, between two buttons. */
async function open() {
  const { api } = await fakeApi("all");
  let form: AddForm | undefined;
  render(() => {
    form = createAddForm(api, Array.from({ length: ROWS }, (_, index) => link(index)).join("\n"), { findJob: () => job });
    return (
      <>
        <button type="button">Before</button>
        <EntryList form={form} sizeBase={1000} />
        <button type="button">After</button>
      </>
    );
  });
  await settleReads();
  return form as AddForm;
}

const focusedRow = () => document.activeElement?.closest("[role=listitem]");
/** The control of the focused row that has focus: its checkbox, or one of its treatments by name. */
const focusedControl = () => {
  const row = within(focusedRow() as HTMLElement);
  const named = ["Skip", "Add again", "Replace"].find((choice) => row.getByRole("radio", { name: choice }) === document.activeElement);
  return named ?? (row.getByRole("checkbox") === document.activeElement ? "checkbox" : "other");
};

describe("the add dialog's rows with controls of their own", () => {
  it("are one stop for Tab: Tab enters the list once and leaves it", async () => {
    await open();
    const user = person();
    expect(screen.getAllByRole("radiogroup").length).toBeGreaterThan(1);
    await user.click(screen.getByRole("button", { name: "Before" }));

    await user.tab();
    expect(focusedRow()?.getAttribute("aria-posinset")).toBe("1");
    await user.tab();

    expect(document.activeElement).toBe(screen.getByRole("button", { name: "After" }));
    await user.tab({ shift: true });
    await user.tab({ shift: true });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Before" }));
  });

  it("moves among a row's controls with Left and Right, and chooses a treatment only with Space", async () => {
    const form = await open();
    const user = person();
    await user.click(screen.getByRole("button", { name: "Before" }));
    await user.tab();

    await user.keyboard("{ArrowRight}");
    expect(focusedControl()).toBe("Skip");
    await user.keyboard("{ArrowRight}");
    expect(focusedControl()).toBe("Add again");
    expect(form.row(link(0))?.duplicate?.choice).toBe("skip");
    await user.keyboard(" ");
    expect(form.row(link(0))?.duplicate?.choice).toBe("add");
    await user.keyboard("{ArrowRight}{ArrowRight}");
    expect(focusedControl()).toBe("Replace");
    await user.keyboard("{ArrowLeft}{ArrowLeft}{ArrowLeft}{ArrowLeft}");
    expect(focusedControl()).toBe("checkbox");

    await user.keyboard("{ArrowRight}{ArrowDown}");
    expect(focusedRow()?.getAttribute("aria-posinset")).toBe("2");
    expect(focusedControl()).toBe("checkbox");
    expect(form.row(link(0))?.duplicate?.choice).toBe("add");
  });
});
