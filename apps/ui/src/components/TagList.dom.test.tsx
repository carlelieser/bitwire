import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, onTestFinished } from "vitest";

import { person } from "../testing/user";
import { TagList } from "./TagList";

/** Whether each Enter reaches the document untaken, which is what a form or sheet around the list sees. */
function watchEnter(): boolean[] {
  const seen: boolean[] = [];
  const controller = new AbortController();
  document.addEventListener("keydown", (event) => event.key === "Enter" && seen.push(event.defaultPrevented), { signal: controller.signal });
  onTestFinished(() => controller.abort());
  return seen;
}

function open() {
  const changes: string[][] = [];
  render(() => <TagList label="Extensions" placeholder="iso" values={["zip"]} onChange={(values) => changes.push(values)} />);
  return { changes, field: screen.getByLabelText("Add to Extensions") as HTMLInputElement, user: person() };
}

describe("a tag list's Enter key", () => {
  it("is left alone, for what holds the list, when the field is empty", async () => {
    const { changes, field } = open();
    const seen = watchEnter();

    fireEvent.keyDown(field, { key: "Enter" });

    expect(changes).toEqual([]);
    expect(seen).toEqual([false]);
  });

  it("adds what was typed and is taken, so what holds the list does not act on it too", async () => {
    const { changes, field, user } = open();
    const seen = watchEnter();
    await user.type(field, "iso");

    fireEvent.keyDown(field, { key: "Enter" });

    expect(changes).toEqual([["zip", "iso"]]);
    expect(seen).toEqual([true]);
  });
});

describe("a tag list under an input method", () => {
  it("adds nothing on the Enter or comma that belongs to a composition, and takes no tag back on its Backspace", () => {
    const { changes, field } = open();

    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    fireEvent.keyDown(field, { key: "Enter", keyCode: 229 });
    fireEvent.keyDown(field, { key: ",", isComposing: true });
    fireEvent.keyDown(field, { key: "Backspace", isComposing: true });

    expect(changes).toEqual([]);
  });

  it("adds what was typed on the next Enter", async () => {
    const { changes, field, user } = open();

    await user.type(field, "iso");
    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    expect(changes).toEqual([]);
    await user.keyboard("{Enter}");

    expect(changes).toEqual([["zip", "iso"]]);
  });
});
