import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { ErrorData } from "../engine/rpc.gen";
import { asked, enter, field, flush, kept, open, pick, trigger } from "../testing/keepHistorySession";

const REFUSAL: ErrorData = { kind: "invalid_input", field: "history.retention", rule: { name: "notARetention" } } as unknown as ErrorData;

async function question() {
  const session = await open("history-retention");
  await pick(session, "Days…");
  await enter(session, "Days to keep", "30");
  return session;
}

const keep = () => screen.getByRole("button", { name: "Keep current setting" }) as HTMLButtonElement;
const remove = () => screen.getByRole("button", { name: "Remove from history" }) as HTMLButtonElement;

describe("confirming the Keep history question", () => {
  it("keeps the dialog open, with the engine's refusal in it and the typed number, when the change is refused", async () => {
    const session = await question();
    session.patch.mockRejectedValueOnce(new EngineError({ code: 1104, message: "Refused.", data: REFUSAL }));

    await session.user.click(remove());
    await flush();

    const dialog = within(asked() as HTMLElement);
    expect(dialog.getByText("Enter a number of days or downloads, or choose Forever.")).toBeTruthy();
    expect(field("Days to keep").value).toBe("30");
    expect(remove().disabled).toBe(false);
    expect(await kept(session.engine)).toBe("forever");
  });

  it("keeps the dialog open, with the reason in it and the typed number, when the call fails", async () => {
    const session = await question();
    session.patch.mockRejectedValueOnce(new Error("The engine left while the question was open."));

    await session.user.click(remove());
    await flush();

    expect(within(asked() as HTMLElement).getByText("The engine left while the question was open.")).toBeTruthy();
    expect(field("Days to keep").value).toBe("30");
  });

  it("turns the Remove button off while the answer is awaited, with the dialog and the number still there", async () => {
    const session = await question();
    let answer: () => void = () => undefined;
    session.patch.mockImplementationOnce(() => new Promise((resolve) => (answer = () => resolve({} as never))));

    await session.user.click(remove());

    expect(asked()).not.toBeNull();
    expect(screen.getByRole("button", { name: "Removing…" }).getAttribute("aria-busy")).toBe("true");
    expect(field("Days to keep").value).toBe("30");
    answer();
    await flush();
    expect(asked()).toBeNull();
  });

  it("does nothing on Esc or Keep current setting while the answer is awaited, and closes once it has come", async () => {
    const session = await question();
    let answer: () => void = () => undefined;
    session.patch.mockImplementationOnce(() => new Promise((resolve) => (answer = () => resolve({} as never))));
    await session.user.click(remove());

    await session.user.keyboard("{Escape}");
    await session.user.click(keep());

    expect(keep().disabled).toBe(true);
    expect(asked()).not.toBeNull();
    answer();
    await flush();
    expect(asked()).toBeNull();
  });

  it("takes the refusal away when Remove is pressed again, and shows a repeated one as a new alert", async () => {
    const session = await question();
    session.patch.mockRejectedValueOnce(new Error("The engine left."));
    await session.user.click(remove());
    await flush();
    const first = within(asked() as HTMLElement).getByRole("alert");
    let refuse: () => void = () => undefined;
    session.patch.mockImplementationOnce(() => new Promise((_resolve, reject) => (refuse = () => reject(new Error("The engine left.")))));

    await session.user.click(remove());

    expect(within(asked() as HTMLElement).queryByRole("alert")).toBeNull();
    refuse();
    await flush();
    const second = within(asked() as HTMLElement).getByRole("alert");
    expect(second.textContent).toBe("The engine left.");
    expect(second).not.toBe(first);
  });

  it("keeps the focus inside the question, with both buttons on, after a refusal", async () => {
    const session = await question();
    session.patch.mockRejectedValueOnce(new Error("The engine left."));

    await session.user.click(remove());
    await flush();

    expect(remove().disabled).toBe(false);
    expect(keep().disabled).toBe(false);
    expect((asked() as HTMLElement).contains(document.activeElement)).toBe(true);
  });

  it("shows no earlier refusal on a question opened later", async () => {
    const session = await question();
    session.patch.mockRejectedValueOnce(new Error("The engine left."));
    await session.user.click(remove());
    await flush();
    await session.user.click(keep());
    await flush();
    await pick(session, "Days…");

    await enter(session, "Days to keep", "29");

    expect(asked()).not.toBeNull();
    expect(within(asked() as HTMLElement).queryByText("The engine left.")).toBeNull();
  });

  it("shows the refusal first in the question, above what it says", async () => {
    const session = await question();
    session.patch.mockRejectedValueOnce(new Error("The engine left."));

    await session.user.click(remove());
    await flush();

    const text = within(asked() as HTMLElement).getByText("The engine left.");
    const body = within(asked() as HTMLElement).getByText("7 downloads will be removed from history. The files stay.");
    expect(text.compareDocumentPosition(body) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("closes once the engine has taken the value, leaving the focus on the number field", async () => {
    const session = await question();

    await session.user.click(remove());
    await flush();

    expect(asked()).toBeNull();
    expect(await kept(session.engine)).toBe("30d");
    expect(document.activeElement).toBe(field("Days to keep"));
  });

  it("ends the question without a change when the safe button is pressed after a refusal", async () => {
    const session = await question();
    session.patch.mockRejectedValueOnce(new Error("The engine left."));
    await session.user.click(remove());
    await flush();

    await session.user.click(keep());
    await flush();

    expect(asked()).toBeNull();
    expect(await kept(session.engine)).toBe("forever");
    expect(document.activeElement).toBe(trigger());
  });
});
