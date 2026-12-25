// The Keep history question while the engine is asked, and the number shown
// behind it (P-101): the focus never falls to the page body. The saved value
// is 400 days over 12 finished downloads, so 30 days asks first.

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { useBrowserFocus } from "../testing/browserFocus";
import { asked, field, flush, kept, open, type Session } from "../testing/keepHistorySession";

useBrowserFocus();

const NAME = "Days to keep";
const button = (name: string) => within(asked() as HTMLElement).getByRole("button", { name }) as HTMLButtonElement;
/** The field even where the page behind a question is hidden from the accessibility tree. */
const numberField = () => screen.getByRole("spinbutton", { name: NAME, hidden: true }) as HTMLInputElement;
const plus = () => screen.getByRole("button", { name: `Increase ${NAME}` });

async function type(session: Session, text: string) {
  await session.user.clear(field(NAME));
  await session.user.type(field(NAME), text);
}

/** 30 typed over the saved 400 and committed with Enter, the question open for 250 ms. */
async function question() {
  const session = await open("history-retention-stored");
  await type(session, "30{Enter}");
  await flush();
  vi.advanceTimersByTime(250);
  return session;
}

describe("the Keep history question while the engine is asked", () => {
  it("keeps the focus on the pressed button, which says it is busy", async () => {
    const session = await open("history-retention-stored");
    session.patch.mockImplementationOnce(() => new Promise(() => undefined));
    await type(session, "30{Enter}");
    await flush();
    vi.advanceTimersByTime(250);

    await session.user.click(button("Remove from history"));

    expect(document.activeElement).toBe(button("Removing…"));
    expect(button("Removing…").getAttribute("aria-busy")).toBe("true");
    expect(button("Keep current setting").disabled).toBe(true);
  });

  it("gives the focus to the number field when the engine accepts", async () => {
    const session = await question();

    await session.user.click(button("Remove from history"));
    await flush();

    expect(asked()).toBeNull();
    expect(document.activeElement).toBe(numberField());
  });

  it("puts the focus on Keep current setting when the engine refuses", async () => {
    const session = await open("history-retention-stored");
    session.patch.mockRejectedValueOnce(new Error("The engine left."));
    await type(session, "30{Enter}");
    await flush();
    vi.advanceTimersByTime(250);

    await session.user.click(button("Remove from history"));
    await flush();

    expect(within(asked() as HTMLElement).getByRole("alert").textContent).toBe("The engine left.");
    expect(document.activeElement).toBe(button("Keep current setting"));
  });
});

describe("the number behind the Keep history question", () => {
  async function typedThenPlus() {
    const session = await open("history-retention-stored");
    await type(session, "30");
    await session.user.click(plus());
    await flush();
    vi.advanceTimersByTime(250);
    return session;
  }

  it("is the number asked about when + is clicked straight after typing it, which does not step it", async () => {
    await typedThenPlus();

    expect(within(asked() as HTMLElement).getByText("Remove downloads older than 30 days from history?")).toBeTruthy();
    expect(numberField().value).toBe("30");
  });

  it("goes back to the saved number on Keep current setting", async () => {
    const session = await typedThenPlus();

    await session.user.click(button("Keep current setting"));

    expect(numberField().value).toBe("400");
    expect(await kept(session.engine)).toBe("400d");
  });

  it("stays the number asked about on Remove from history", async () => {
    const session = await typedThenPlus();

    await session.user.click(button("Remove from history"));
    await flush();

    expect(numberField().value).toBe("30");
    expect(await kept(session.engine)).toBe("30d");
  });

  it("is stepped by a click of + when nothing was typed", async () => {
    const session = await open("history-retention-stored");

    await session.user.click(plus());
    await flush();

    expect(field(NAME).value).toBe("401");
    expect(asked()).toBeNull();
  });
});

describe("keys typed ahead of the Keep history question", () => {
  it("leave the focus on the safe button when Tab follows Enter at once", async () => {
    const session = await open("history-retention-stored");
    await type(session, "30{Enter}");
    await flush();

    await session.user.tab();

    expect(document.activeElement).toBe(button("Keep current setting"));
  });

  it("move the focus again once the question has been open for 250 ms", async () => {
    const session = await question();

    await session.user.tab();

    expect(document.activeElement).toBe(button("Remove from history"));
  });
});
