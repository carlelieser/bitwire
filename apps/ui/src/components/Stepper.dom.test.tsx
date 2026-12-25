import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { Stepper } from "./Stepper";

function open() {
  const committed: string[] = [];
  render(() => <Stepper label="Connections" text="4" value={4} min={1} max={32} isInvalid={false} onInput={() => undefined} onCommit={(text) => void committed.push(text)} />);
  return { committed, field: screen.getByRole("spinbutton") };
}

describe("a stepper under an input method", () => {
  it("leaves the Enter that ends a composition, and the arrows that choose in it, to the method", () => {
    const { committed, field } = open();

    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    fireEvent.keyDown(field, { key: "Enter", keyCode: 229 });
    fireEvent.keyDown(field, { key: "ArrowUp", isComposing: true });

    expect(committed).toEqual([]);
  });

  it("commits on the next Enter and steps on an arrow", () => {
    const { committed, field } = open();

    fireEvent.keyDown(field, { key: "Enter" });
    fireEvent.keyDown(field, { key: "ArrowUp" });

    expect(committed).toEqual(["4", "5"]);
  });
});
