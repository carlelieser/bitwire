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

  it("sends the changed number when a button press takes the focus out of the field, without stepping it", async () => {
    const { user, patch, field } = await open();

    await user.click(screen.getByRole("button", { name: `Increase ${name}` }));
    await user.click(screen.getByRole("button", { name: `Increase ${name}` }));
    await flush();

    expect(patch).toHaveBeenCalledTimes(1);
    expect(patch).toHaveBeenCalledWith({ [key]: sent });
    expect(field(name).value).toBe(stepped);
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

describe("a refused number", () => {
  it("shows the reason under the row once, and the control reverts", async () => {
    const { user, patch, field } = await open();
    patch.mockRejectedValueOnce(new Error("The engine will not take that."));
    await user.click(field("Per download"));
    await user.keyboard("{ArrowUp}{Enter}");
    await flush();

    expect(screen.getByText("The engine will not take that.")).toBeTruthy();
    expect(field("Per download").value).toBe("12");
    expect(patch).toHaveBeenCalledTimes(1);
  });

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
