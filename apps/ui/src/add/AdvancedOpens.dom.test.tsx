import { render, screen } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const CAPPED = "https://files.example/limit-capped.iso";

async function open() {
  const { api, transport } = await fakeApi("request-options");
  render(() => (
    <AddDialog api={api} transport={transport} isStandalone={false} initial={CAPPED} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />
  ));
  await settleReads();
  return person();
}

const advanced = () => screen.getByRole("button", { name: /Advanced/ });
const amount = () => screen.getByLabelText("Speed limit, amount") as HTMLInputElement;

beforeEach(() => localStorage.clear());

describe("the Advanced section after the engine refuses an option", () => {
  it("opens when the refusal arrives and stays open, with focus in the field, while the refusal is corrected", async () => {
    const user = await open();
    await user.click(advanced());
    await user.click(screen.getByRole("switch", { name: "Speed limit" }));
    await user.clear(amount());
    await user.type(amount(), "5");
    await user.click(advanced());
    expect(advanced().getAttribute("aria-expanded")).toBe("false");

    await user.click(screen.getByRole("button", { name: "Download" }));
    await settleReads();
    expect(advanced().getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText("Enter a speed from 1 KB/s to 2 MB/s.")).toBeTruthy();

    const field = amount();
    field.focus();
    await user.keyboard("{Backspace}");
    expect(screen.queryByText("Enter a speed from 1 KB/s to 2 MB/s.")).toBeNull();
    expect(advanced().getAttribute("aria-expanded")).toBe("true");
    expect(amount()).toBe(field);
    expect(document.activeElement).toBe(field);
    await user.keyboard("2");
    expect(amount()).toBe(field);
    expect(document.activeElement).toBe(field);
    expect(field.value).toBe("2");
  });

  it("stays closed where the person closed it, until the next refusal", async () => {
    const user = await open();
    await user.click(advanced());
    await user.click(screen.getByRole("switch", { name: "Speed limit" }));
    await user.clear(amount());
    await user.type(amount(), "5");
    await user.click(advanced());
    await user.click(screen.getByRole("button", { name: "Download" }));
    await settleReads();

    await user.click(advanced());
    expect(advanced().getAttribute("aria-expanded")).toBe("false");
  });
});

describe("an option typed that is not a valid value", () => {
  const FIRST = "https://files.example/first.iso";
  const SECOND = "https://files.example/second.iso";

  async function openTwo() {
    const { api, transport } = await fakeApi("request-options");
    render(() => (
      <AddDialog api={api} transport={transport} isStandalone={false} initial={`${FIRST}\n${SECOND}`} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />
    ));
    await settleReads();
    return person();
  }

  it("is named in the row and opens the section when the person goes to the row, while Download stays disabled", async () => {
    const user = await openTwo();
    const rows = () => screen.getAllByRole("listitem");
    await user.click(rows()[1] as HTMLElement);
    await user.click(advanced());
    const connections = screen.getByLabelText("Connections") as HTMLInputElement;
    await user.type(connections, "99");
    await user.click(advanced());
    expect(advanced().getAttribute("aria-expanded")).toBe("false");
    expect(rows()[1]?.textContent).toContain("See Advanced");
    expect(rows()[0]?.textContent).not.toContain("See Advanced");
    expect((screen.getByRole("button", { name: "Download" }) as HTMLButtonElement).disabled).toBe(true);

    await user.click(rows()[0] as HTMLElement);
    await user.click(rows()[1] as HTMLElement);
    expect(advanced().getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText("Enter a whole number from 1 to 32.")).toBeTruthy();
  });
});
