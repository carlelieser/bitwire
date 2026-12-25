// The saved value is 400 days over 12 finished downloads: 30 days asks first, 500 does not.

import { fireEvent, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { useBrowserFocus } from "../testing/browserFocus";
import { asked, field, flush, kept, open, type Session } from "../testing/keepHistorySession";

useBrowserFocus();

const NAME = "Days to keep";
const plus = () => screen.getByRole("button", { name: `Increase ${NAME}` });
const minus = () => screen.getByRole("button", { name: `Decrease ${NAME}` });
const numberField = () => screen.getByRole("spinbutton", { name: NAME, hidden: true }) as HTMLInputElement;

async function typeOver(session: Session, text: string) {
  await session.user.clear(field(NAME));
  await session.user.type(field(NAME), text);
}

const heading = () => {
  expect(asked()).not.toBeNull();
  return within(asked() as HTMLElement).getByRole("heading").textContent;
};

describe("a + or − press after a number was typed", () => {
  it("commits the typed number on + without stepping it, and asks about it", async () => {
    const session = await open("history-retention-stored");
    await typeOver(session, "30");

    await session.user.click(plus());
    await flush();

    expect(heading()).toBe("Remove downloads older than 30 days from history?");
    expect(numberField().value).toBe("30");
    expect(session.count).toHaveBeenCalledTimes(1);
    expect(session.count).toHaveBeenCalledWith({ retention: "30d" });
  });

  it("does the same on −", async () => {
    const session = await open("history-retention-stored");
    await typeOver(session, "30");

    await session.user.click(minus());
    await flush();

    expect(heading()).toBe("Remove downloads older than 30 days from history?");
    expect(numberField().value).toBe("30");
    expect(session.count).toHaveBeenCalledWith({ retention: "30d" });
  });

  it("saves a number that needs no question as typed, not stepped", async () => {
    const session = await open("history-retention-stored");
    await typeOver(session, "500");

    await session.user.click(plus());
    await flush();

    expect(asked()).toBeNull();
    expect(field(NAME).value).toBe("500");
    expect(await kept(session.engine)).toBe("500d");
  });

  it("commits once when the field has already been left by the time the click arrives", async () => {
    const session = await open("history-retention-stored");
    await typeOver(session, "30");

    fireEvent.pointerDown(plus());
    field(NAME).blur();
    fireEvent.click(plus());
    await flush();

    expect(heading()).toBe("Remove downloads older than 30 days from history?");
    expect(numberField().value).toBe("30");
    expect(session.count).toHaveBeenCalledTimes(1);
  });
});

describe("a + press with nothing typed", () => {
  it("steps the shown number and saves it only when the field is left", async () => {
    const session = await open("history-retention-stored");

    await session.user.click(plus());
    await flush();

    expect(field(NAME).value).toBe("401");
    expect(document.activeElement).toBe(field(NAME));
    expect(session.patch).not.toHaveBeenCalled();
    await session.user.tab();
    await flush();
    expect(await kept(session.engine)).toBe("401d");
  });
});
