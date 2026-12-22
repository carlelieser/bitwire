import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { person } from "../testing/user";
import { TagList } from "./TagList";

function open() {
  const changes: string[][] = [];
  render(() => <TagList label="Extensions" placeholder="iso" values={["zip"]} onChange={(values) => changes.push(values)} />);
  return { changes, field: screen.getByLabelText("Add to Extensions") as HTMLInputElement, user: person() };
}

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
