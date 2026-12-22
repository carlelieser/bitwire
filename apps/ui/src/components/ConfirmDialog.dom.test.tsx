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

  it("says in the dialog, as an alert, why what was confirmed was not done", () => {
    open({ isHeld: true, problem: "Fonts was not removed." });

    expect(within(screen.getByRole("alertdialog")).getByRole("alert").textContent).toBe("Fonts was not removed.");
  });

  it("cannot be confirmed while busy or off, and can still be kept", async () => {
    const { onClose, onConfirm, user } = open({ isBusy: true, isConfirmOff: true });

    await user.click(screen.getByRole("button", { name: "Remove" }));
    expect((screen.getByRole("button", { name: "Remove" }) as HTMLButtonElement).disabled).toBe(true);
    expect(onConfirm).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Keep" }));

    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
