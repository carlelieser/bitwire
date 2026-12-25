// Where the focus goes when a sheet or dialog closes: back to the control the
// person came from, only when it was lost and only if that control is still there.

import { render, screen } from "@solidjs/testing-library";
import { createSignal, type JSX, Show } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { person, settle } from "../testing/user";
import { ConfirmDialog } from "./ConfirmDialog";
import { Sheet } from "./Sheet";

type Kind = "sheet" | "confirm";
const KINDS: Kind[] = ["sheet", "confirm"];

function Surface(props: { kind: Kind; name: string; onClose: () => void; onConfirm?: () => void; fallbackFocus?: () => void }): JSX.Element {
  return props.kind === "sheet" ? (
    <Sheet
      title={props.name}
      isOpen={true}
      onClose={props.onClose}
      footer={
        <button type="button" onClick={props.onConfirm ?? props.onClose}>
          {`Go ${props.name}`}
        </button>
      }
    >
      <input aria-label={`Field ${props.name}`} />
    </Sheet>
  ) : (
    <ConfirmDialog title={props.name} body="Body." keep="Keep" confirm={`Go ${props.name}`} fallbackFocus={props.fallbackFocus} onClose={props.onClose} onConfirm={props.onConfirm ?? (() => undefined)} />
  );
}

/** A button that opens `first`; its Go button closes it and opens `second` in the same moment. */
function Chain(props: { first: Kind; second: Kind }) {
  const [step, setStep] = createSignal(0);
  return (
    <>
      <button type="button" onClick={() => setStep(1)}>
        Open
      </button>
      <Show when={step() === 1}>
        <Surface kind={props.first} name="A" onClose={() => setStep(0)} onConfirm={() => setStep(2)} />
      </Show>
      <Show when={step() === 2}>
        <Surface kind={props.second} name="B" onClose={() => setStep(0)} />
      </Show>
    </>
  );
}

const open = () => screen.getByRole("button", { name: "Open" });
const go = (name: string) => screen.getByRole("button", { name: `Go ${name}` });
/** The sheet or dialog holding the Go button of `name`; Kobalte gives a dialog opened as another closes the alertdialog role. */
const dialogOf = (name: string) => go(name).closest('[role$="dialog"]');

describe.each(KINDS.flatMap((first) => KINDS.map((second) => [first, second] as const)))("a %s whose confirm opens a %s as it closes", (first, second) => {
  async function chain() {
    const user = person();
    render(() => <Chain first={first} second={second} />);
    await user.click(open());
    settle();
    await user.click(go("A"));
    settle();
    return user;
  }

  it("gives the focus to the second", async () => {
    await chain();

    expect(dialogOf("B")?.contains(document.activeElement)).toBe(true);
  });

  it("returns the focus, when the last closes, to the control the person came from", async () => {
    const user = await chain();

    await user.click(go("B"));
    settle();
    await vi.advanceTimersByTimeAsync(0);

    expect(document.activeElement).toBe(open());
  });
});

describe.each(KINDS)("a %s that closes", (kind) => {
  function Plain(props: { onGo?: () => void; fallbackFocus?: () => void; opener?: { current?: HTMLElement } }) {
    const [isOpen, setOpen] = createSignal(false);
    return (
      <>
        <button type="button" onClick={() => setOpen(true)} ref={(element) => props.opener !== undefined && (props.opener.current = element)}>
          Open
        </button>
        <button type="button">Elsewhere</button>
        <Show when={isOpen()}>
          <Surface
            kind={kind}
            name="A"
            fallbackFocus={props.fallbackFocus}
            onClose={() => setOpen(false)}
            onConfirm={() => {
              setOpen(false);
              props.onGo?.();
            }}
          />
        </Show>
      </>
    );
  }

  it("returns the focus to its opener while the opener is there", async () => {
    const user = person();
    render(() => <Plain />);
    await user.click(open());
    settle();

    await user.click(go("A"));
    settle();

    expect(document.activeElement).toBe(open());
  });

  it("leaves the focus where it is when it has already moved to a live element", async () => {
    const user = person();
    render(() => <Plain onGo={() => screen.getByRole("button", { name: "Elsewhere" }).focus()} />);
    await user.click(open());
    settle();

    await user.click(go("A"));
    settle();

    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Elsewhere" }));
  });

  it("makes no focus call to an opener that is gone from the page", async () => {
    const user = person();
    const fallbackFocus = vi.fn();
    const opener: { current?: HTMLElement } = {};
    render(() => <Plain opener={opener} fallbackFocus={fallbackFocus} />);
    await user.click(open());
    settle();
    const focus = vi.spyOn(opener.current as HTMLElement, "focus");
    opener.current?.remove();

    await user.click(go("A"));
    settle();

    expect(focus).not.toHaveBeenCalled();
    expect(document.activeElement).toBe(document.body);
    expect(fallbackFocus).toHaveBeenCalledTimes(kind === "confirm" ? 1 : 0);
  });
});
