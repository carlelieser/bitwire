import { render, screen, within } from "@solidjs/testing-library";
import { createSignal, Show } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { LinkError, refusalOf, unknownOutcome } from "../engine/errors";
import { person } from "../testing/user";
import { ConfirmDialog, type ConfirmDialogProps } from "./ConfirmDialog";
import { type Cover, CoverContext } from "./cover";

/** What a held change answers when its connection closed before the engine did. */
const lostOutcome = () => refusalOf(new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false }), "closed");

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

describe("a held confirm dialog whose answer never came (P-122)", () => {
  const warn = { isHeld: true, unknownText: "It may or may not have been done." };
  const alertOf = () => within(screen.getByRole("alertdialog")).getByRole("status");

  it("says so as a warning in its own words, with the focus on the safe button, and takes the press again", async () => {
    const onConfirm = vi.fn(async () => lostOutcome());
    const { onClose, user } = open({ ...warn, onConfirm });

    await user.click(screen.getByRole("button", { name: "Remove" }));

    expect(alertOf().textContent).toBe("It may or may not have been done.");
    expect(alertOf().closest("[data-severity]")?.getAttribute("data-severity")).toBe("warning");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Keep" }));
    expect(onClose).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Remove" }));
    expect(onConfirm).toHaveBeenCalledTimes(2);
  });

  it("uses the engine's words for it when the dialog has none of its own", async () => {
    open({ isHeld: true, onConfirm: async () => lostOutcome() });

    await person().click(screen.getByRole("button", { name: "Remove" }));

    expect(alertOf().textContent).toBe(unknownOutcome());
  });

  it("takes a refusal that only has the same words for a failure, as the typed outcome alone is unknown", async () => {
    open({ ...warn, onConfirm: async () => unknownOutcome() });

    await person().click(screen.getByRole("button", { name: "Remove" }));

    const failure = within(screen.getByRole("alertdialog")).getByRole("alert");
    expect(failure.textContent).toBe(unknownOutcome());
    expect(failure.closest("[data-severity]")?.getAttribute("data-severity")).toBe("danger");
  });
});

describe("a held confirm dialog that closes with its opener gone", () => {
  it("gives the focus to where the window's main region says, not to the page", async () => {
    const opener = document.body.appendChild(document.createElement("button"));
    opener.focus();
    const [isOpen, setOpen] = createSignal(true);
    const fallback = vi.fn();
    render(() => (
      <Show when={isOpen()}>
        <ConfirmDialog title="Remove Fonts?" body="Two." keep="Keep" confirm="Remove" isHeld={true} fallbackFocus={fallback} onClose={() => setOpen(false)} onConfirm={async () => undefined} />
      </Show>
    ));
    opener.remove();

    await person().click(screen.getByRole("button", { name: "Remove" }));
    await vi.advanceTimersByTimeAsync(0);

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(fallback).toHaveBeenCalledTimes(1);
  });

  it("gives it back to the opener while the opener is there", async () => {
    const opener = document.body.appendChild(document.createElement("button"));
    opener.focus();
    const [isOpen, setOpen] = createSignal(true);
    const fallback = vi.fn();
    render(() => (
      <Show when={isOpen()}>
        <ConfirmDialog title="Remove Fonts?" body="Two." keep="Keep" confirm="Remove" isHeld={true} fallbackFocus={fallback} onClose={() => setOpen(false)} onConfirm={async () => undefined} />
      </Show>
    ));

    await person().click(screen.getByRole("button", { name: "Remove" }));
    await vi.advanceTimersByTimeAsync(0);

    expect(document.activeElement).toBe(opener);
    expect(fallback).not.toHaveBeenCalled();
    opener.remove();
  });
});

describe("a confirm dialog open when the engine comes back from Start failed (P-159, P-163)", () => {
  function openUnderCover(props: Partial<ConfirmDialogProps>) {
    const [restarts, setRestarts] = createSignal(0);
    const cover: Cover = { isOn: () => false, restarts };
    const onClose = vi.fn();
    render(() => (
      <CoverContext.Provider value={cover}>
        <ConfirmDialog title="Remove Fonts?" body="Two downloads." keep="Keep" confirm="Remove" isHeld={true} onClose={onClose} onConfirm={async () => undefined} {...props} />
      </CoverContext.Provider>
    ));
    return { onClose, restart: () => setRestarts((count) => count + 1) };
  }

  it("closes, as the question may no longer hold", () => {
    const { onClose, restart } = openUnderCover({});

    restart();

    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("stays when it shows the engine's unknown outcome, which is read first", async () => {
    const { onClose, restart } = openUnderCover({ unknownText: "It may or may not have been done.", onConfirm: async () => lostOutcome() });
    await person().click(screen.getByRole("button", { name: "Remove" }));

    restart();

    expect(onClose).not.toHaveBeenCalled();
    expect(screen.getByRole("alertdialog")).toBeTruthy();
  });

  it("closes when it shows a failure that only has the same words as the unknown outcome", async () => {
    const { onClose, restart } = openUnderCover({ onConfirm: async () => unknownOutcome() });
    await person().click(screen.getByRole("button", { name: "Remove" }));

    restart();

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
