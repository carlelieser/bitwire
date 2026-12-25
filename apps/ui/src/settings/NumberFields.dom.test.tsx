// Every Settings number field (P-71, #293): a step fills the field and sends nothing; Enter or leaving it sends once; Esc puts the saved value back.

import { screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { flush, openSection } from "../testing/settingsSection";

const FIELDS = [
  { name: "Per download", key: "connections.per_job", stored: "12", stepped: "13", sent: 13 },
  { name: "Retries per source", key: "retry.max_attempts", stored: "20", stepped: "21", sent: 21 },
  { name: "Silent server timeout", key: "connections.read_timeout", stored: "1", stepped: "2", sent: "2m" },
  { name: "Show stalled after", key: "connections.stall_after", stored: "10", stepped: "11", sent: "11s" },
  { name: "Longest requested wait", key: "retry.max_after", stored: "1", stepped: "2", sent: "2h" },
] as const;

/** What the engine is sent for `count`: a plain number, or the count with the unit of the example `sent`. */
const sentFor = (sent: number | string, count: number) => (typeof sent === "number" ? count : `${count}${sent.slice(-1)}`);

async function open() {
  const session = await openSection("connections");
  const patch = vi.spyOn(session.engine, "settingsPatch");
  const field = (name: string) => screen.getByRole("spinbutton", { name }) as HTMLInputElement;
  return { ...session, patch, field };
}

describe.each(FIELDS)("the $name field", ({ name, key, stored, stepped, sent }) => {
  it("fills the field on arrow keys and sends nothing", async () => {
    const { user, patch, field } = await open();
    expect(field(name).value).toBe(stored);

    await user.click(field(name));
    await user.keyboard("{ArrowUp}");
    await flush();

    expect(field(name).value).toBe(stepped);
    expect(patch).not.toHaveBeenCalled();
  });

  it("fills the field on a click of + and puts the focus in it, sending nothing", async () => {
    const { user, patch, field } = await open();

    await user.click(screen.getByRole("button", { name: `Increase ${name}` }));
    await flush();

    expect(field(name).value).toBe(stepped);
    expect(document.activeElement).toBe(field(name));
    expect(patch).not.toHaveBeenCalled();
  });

  it("steps from the number shown on every click of + and sends nothing, then sends the shown number once on Enter", async () => {
    const { user, patch, field } = await open();
    const plus = () => screen.getByRole("button", { name: `Increase ${name}` });

    for (let click = 0; click < 5; click++) {
      await user.click(plus());
    }
    await flush();

    expect(field(name).value).toBe(String(Number(stored) + 5));
    expect(patch).not.toHaveBeenCalled();
    await user.keyboard("{Enter}");
    await flush();
    expect(patch).toHaveBeenCalledTimes(1);
    expect(patch).toHaveBeenCalledWith({ [key]: sentFor(sent, Number(stored) + 5) });
  });

  it("steps down from the number shown on clicks of − and sends nothing", async () => {
    const { user, patch, field } = await open();
    const plus = () => screen.getByRole("button", { name: `Increase ${name}` });
    const minus = () => screen.getByRole("button", { name: `Decrease ${name}` });

    await user.click(plus());
    await user.click(plus());
    await user.click(plus());
    await user.click(minus());
    await user.click(minus());
    await flush();

    expect(field(name).value).toBe(String(Number(stored) + 1));
    expect(patch).not.toHaveBeenCalled();
  });

  it("sends a typed number once on a click of +, without stepping it", async () => {
    const { user, patch, field } = await open();
    await user.clear(field(name));
    await user.type(field(name), "7");

    await user.click(screen.getByRole("button", { name: `Increase ${name}` }));
    await flush();

    expect(field(name).value).toBe("7");
    expect(patch).toHaveBeenCalledTimes(1);
    expect(patch).toHaveBeenCalledWith({ [key]: sentFor(sent, 7) });
  });

  it("sends one change on Enter", async () => {
    const { user, patch, field } = await open();
    await user.click(field(name));
    await user.keyboard("{ArrowUp}{Enter}");
    await flush();

    expect(patch).toHaveBeenCalledTimes(1);
    expect(patch).toHaveBeenCalledWith({ [key]: sent });
  });

  it("sends one change when the field is left", async () => {
    const { user, patch, field } = await open();
    await user.click(field(name));
    await user.keyboard("{ArrowUp}");

    await user.tab();
    await flush();

    expect(patch).toHaveBeenCalledTimes(1);
    expect(patch).toHaveBeenCalledWith({ [key]: sent });
  });

  it("sends the change once when Enter is followed by leaving the field", async () => {
    const { user, patch, field } = await open();
    await user.click(field(name));
    await user.keyboard("{ArrowUp}{Enter}");
    await user.tab();
    await flush();

    expect(patch).toHaveBeenCalledTimes(1);
  });

  it("puts the saved value back on Esc, and sends nothing when the field is left", async () => {
    const { user, patch, field } = await open();
    await user.click(field(name));
    await user.keyboard("{ArrowUp}{ArrowUp}");

    await user.keyboard("{Escape}");
    await user.tab();
    await flush();

    expect(field(name).value).toBe(stored);
    expect(patch).not.toHaveBeenCalled();
  });

  it("sends nothing when the field is left unchanged", async () => {
    const { user, patch, field } = await open();

    await user.click(field(name));
    await user.tab();
    await flush();

    expect(patch).not.toHaveBeenCalled();
  });

  it("sends the stepped value once when + is clicked and the field is then left", async () => {
    const { user, patch, field } = await open();
    await user.click(screen.getByRole("button", { name: `Increase ${name}` }));
    await user.tab();
    await flush();

    expect(patch).toHaveBeenCalledTimes(1);
    expect(patch).toHaveBeenCalledWith({ [key]: sent });
    expect(field(name).value).toBe(stepped);
  });
});

const REASON = "The engine will not take that.";

describe.each(FIELDS)("a refused $name", ({ name, key, stored, stepped, sent }) => {
  it("keeps the stepped number with the reason under it, and sends it once", async () => {
    const { user, patch, field } = await open();
    patch.mockRejectedValueOnce(new Error(REASON));
    await user.click(field(name));
    await user.keyboard("{ArrowUp}{Enter}");
    await flush();

    expect(screen.getByText(REASON)).toBeTruthy();
    expect(field(name).value).toBe(stepped);
    expect(field(name).getAttribute("aria-invalid")).toBe("true");
    expect(patch).toHaveBeenCalledTimes(1);

    await user.tab();
    await flush();
    expect(patch).toHaveBeenCalledTimes(1);
    expect(field(name).value).toBe(stepped);
  });

  it("restores the saved value on Esc, clears the reason, and sends nothing more", async () => {
    const { user, patch, field } = await open();
    patch.mockRejectedValueOnce(new Error(REASON));
    await user.click(field(name));
    await user.keyboard("{ArrowUp}{Enter}");
    await flush();

    await user.keyboard("{Escape}");
    await user.tab();
    await flush();

    expect(field(name).value).toBe(stored);
    expect(screen.queryByText(REASON)).toBeNull();
    expect(patch).toHaveBeenCalledTimes(1);
  });

  it("clears the reason when edited, and the next Enter sends as normal", async () => {
    const { user, patch, field } = await open();
    patch.mockRejectedValueOnce(new Error(REASON));
    await user.click(field(name));
    await user.keyboard("{ArrowUp}{Enter}");
    await flush();

    await user.keyboard("{ArrowUp}");
    expect(screen.queryByText(REASON)).toBeNull();
    await user.keyboard("{Enter}");
    await flush();

    expect(patch).toHaveBeenCalledTimes(2);
    expect(patch).toHaveBeenLastCalledWith({ [key]: sentFor(sent, Number(stored) + 2) });
  });

  it("steps from the refused number on a click of +, and sends nothing", async () => {
    const { user, patch, field } = await open();
    patch.mockRejectedValueOnce(new Error(REASON));
    await user.click(field(name));
    await user.keyboard("{ArrowUp}{Enter}");
    await flush();

    await user.click(screen.getByRole("button", { name: `Increase ${name}` }));
    await flush();

    expect(field(name).value).toBe(String(Number(stored) + 2));
    expect(patch).toHaveBeenCalledTimes(1);
  });
});

describe("a refused number", () => {

  it("shows a typed number out of range, and sends nothing", async () => {
    const { user, patch, field } = await open();
    await user.clear(field("Per download"));
    await user.type(field("Per download"), "99{Enter}");
    await flush();

    expect(screen.getByText("Enter a whole number from 1 to 32.")).toBeTruthy();
    expect(patch).not.toHaveBeenCalled();
    expect(field("Per download").value).toBe("99");
  });
});
