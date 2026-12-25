import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { person } from "../testing/user";
import { ConfirmDialog, type ConfirmDialogProps } from "./ConfirmDialog";

function open(props: Partial<ConfirmDialogProps> = {}) {
  const onClose = vi.fn();
  const onConfirm = vi.fn();
  render(() => <ConfirmDialog title="Remove Fonts?" body="Two downloads." keep="Keep" confirm="Remove" onClose={onClose} onConfirm={onConfirm} {...props} />);
  return { onClose, onConfirm, user: person() };
}

describe("a confirm dialog", () => {
  it("closes when confirmed, and then does what was asked", async () => {
    const { onClose, onConfirm, user } = open();

    await user.click(screen.getByRole("button", { name: "Remove" }));

    expect(onClose).toHaveBeenCalledTimes(1);
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("stays open when confirmed while held, for the caller to close", async () => {
    const { onClose, onConfirm, user } = open({ isHeld: true });

    await user.click(screen.getByRole("button", { name: "Remove" }));

    expect(onConfirm).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByRole("alertdialog")).toBeTruthy();
  });

  it("says in the dialog, as an alert, why what was confirmed was not done", async () => {
    const { user } = open({ isHeld: true, onConfirm: async () => "Fonts was not removed." });

    await user.click(screen.getByRole("button", { name: "Remove" }));

    expect(within(screen.getByRole("alertdialog")).getByRole("alert").textContent).toBe("Fonts was not removed.");
  });

  it("cannot be confirmed while off, and can still be kept", async () => {
    const { onClose, onConfirm, user } = open({ isConfirmOff: true });

    await user.click(screen.getByRole("button", { name: "Remove" }));
    expect((screen.getByRole("button", { name: "Remove" }) as HTMLButtonElement).disabled).toBe(true);
    expect(onConfirm).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Keep" }));

    expect(onClose).toHaveBeenCalledTimes(1);
  });
});

describe("a confirm dialog's first 250 ms", () => {
  const safe = () => screen.getByRole("button", { name: "Keep" });

  it("ignores every key but Esc, so Tab does not leave the safe button and Enter does not press it", async () => {
    const { onClose, user } = open();

    await user.tab();
    await user.keyboard("{Enter}");
    await user.keyboard(" ");

    expect(document.activeElement).toBe(safe());
    expect(onClose).not.toHaveBeenCalled();
  });

  it("lets Esc through, and the dialog cancels", async () => {
    const { onClose, user } = open();

    await user.keyboard("{Escape}");

    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("takes keys again once 250 ms have passed", async () => {
    const { onClose, user } = open();
    vi.advanceTimersByTime(250);

    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Remove" }));
    await user.tab({ shift: true });
    await user.keyboard("{Enter}");

    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
