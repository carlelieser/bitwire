import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { person } from "../testing/user";
import { SearchField } from "./SearchField";

function Host(props: { onLeave?: () => void }) {
  const [text, setText] = createSignal("");
  return (
    <>
      <button type="button">Elsewhere</button>
      <SearchField value={text()} isMac={false} isBusy={false} describedBy={undefined} onInput={setText} onLeave={() => props.onLeave?.()} attach={() => undefined} />
    </>
  );
}

const field = () => screen.getByRole("searchbox", { name: "Search downloads" }) as HTMLInputElement;

describe("SearchField", () => {
  it("is focused, with its text selected, by Ctrl+F from anywhere", async () => {
    const user = person();
    render(() => <Host />);
    await user.type(field(), "report");
    await user.click(screen.getByRole("button", { name: "Elsewhere" }));

    fireEvent.keyDown(document.body, { key: "f", code: "KeyF", ctrlKey: true });

    expect(document.activeElement).toBe(field());
    expect([field().selectionStart, field().selectionEnd]).toEqual([0, 6]);
  });

  it("leaves Ctrl+F alone while a dialog is open", () => {
    render(() => (
      <>
        <Host />
        <div role="dialog" />
      </>
    ));

    fireEvent.keyDown(document.body, { key: "f", code: "KeyF", ctrlKey: true });

    expect(document.activeElement).not.toBe(field());
  });

  it("hints its shortcut while empty, and offers to clear once it holds text", async () => {
    const user = person();
    render(() => <Host />);
    expect(screen.getByText("Ctrl+F")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Clear search field" })).toBeNull();

    await user.type(field(), "ab");

    expect(screen.queryByText("Ctrl+F")).toBeNull();
    expect(screen.getByRole("button", { name: "Clear search field" })).toBeTruthy();
  });

  it("clears with its button and keeps the focus", async () => {
    const user = person();
    render(() => <Host />);
    await user.type(field(), "ab");

    await user.click(screen.getByRole("button", { name: "Clear search field" }));

    expect(field().value).toBe("");
    expect(document.activeElement).toBe(field());
  });

  it("clears on Esc and stays, and on Esc in an empty field goes on to the list", async () => {
    const onLeave = vi.fn();
    const user = person();
    render(() => <Host onLeave={onLeave} />);
    await user.type(field(), "ab");

    await user.keyboard("{Escape}");
    expect(field().value).toBe("");
    expect(document.activeElement).toBe(field());
    expect(onLeave).not.toHaveBeenCalled();
    await user.keyboard("{Escape}");

    expect(onLeave).toHaveBeenCalledTimes(1);
  });

  it("goes on to the list on the down arrow and on Enter, and keeps its text", async () => {
    const onLeave = vi.fn();
    const user = person();
    render(() => <Host onLeave={onLeave} />);
    await user.type(field(), "ab");

    await user.keyboard("{ArrowDown}{Enter}");

    expect(onLeave).toHaveBeenCalledTimes(2);
    expect(field().value).toBe("ab");
  });

  it("keeps the keys it handles from reaching what holds it", async () => {
    const onHolderKey = vi.fn();
    const user = person();
    render(() => (
      <div onKeyDown={onHolderKey}>
        <Host />
      </div>
    ));
    await user.type(field(), "ab");
    onHolderKey.mockClear();

    await user.keyboard("{Escape}{ArrowDown}");
    expect(onHolderKey).not.toHaveBeenCalled();
    await user.keyboard("c");

    expect(onHolderKey).toHaveBeenCalledTimes(1);
  });

  it("leaves Enter, the down arrow, and Esc to the input method while it composes, and takes them again once it ends", async () => {
    const onLeave = vi.fn();
    const user = person();
    render(() => <Host onLeave={onLeave} />);
    await user.type(field(), "ab");
    fireEvent.compositionStart(field());

    const isLeftAlone = ["Enter", "ArrowDown", "Escape"].map((key) => fireEvent.keyDown(field(), { key, isComposing: true }));

    expect(isLeftAlone).toEqual([true, true, true]);
    expect(onLeave).not.toHaveBeenCalled();
    expect(field().value).toBe("ab");
    fireEvent.compositionEnd(field());
    expect(fireEvent.keyDown(field(), { key: "Enter" })).toBe(false);
    expect(onLeave).toHaveBeenCalledTimes(1);
  });

  it("finds the key by where it is, so a layout of another script focuses it too, and not the modifier-less or other keys", () => {
    render(() => <Host />);

    fireEvent.keyDown(document.body, { key: "а", code: "KeyF", ctrlKey: true });
    expect(document.activeElement).toBe(field());
    field().blur();
    fireEvent.keyDown(document.body, { key: "а", code: "KeyF" });
    fireEvent.keyDown(document.body, { key: "f", code: "KeyG", ctrlKey: true });

    expect(document.activeElement).not.toBe(field());
  });

  it("takes the Command key on a Mac and not Control", () => {
    render(() => <SearchField value="" isMac={true} isBusy={false} describedBy={undefined} onInput={() => undefined} onLeave={() => undefined} attach={() => undefined} />);

    fireEvent.keyDown(document.body, { key: "f", code: "KeyF", ctrlKey: true });
    expect(document.activeElement).not.toBe(field());
    fireEvent.keyDown(document.body, { key: "f", code: "KeyF", metaKey: true });

    expect(document.activeElement).toBe(field());
  });
});
