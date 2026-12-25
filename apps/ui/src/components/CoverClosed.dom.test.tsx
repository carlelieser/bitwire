// A menu, a select or a popover open when Start failed covers the window stays
// closed after the restart, and focus is on the control that opened it (P-163,
// P-145).

import { render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { person, settle } from "../testing/user";
import { type Cover, CoverContext } from "./cover";
import { Menu } from "./Menu";
import { Popover } from "./Popover";
import { Select } from "./Select";
import { SplitButton } from "./SplitButton";

/** The window under a cover the test turns on and off; `restart` is the engine coming back from Start failed. */
function covered(children: () => import("solid-js").JSX.Element) {
  const [isOn, setOn] = createSignal(false);
  const [restarts, setRestarts] = createSignal(0);
  const cover: Cover = { isOn, restarts };
  render(() => <CoverContext.Provider value={cover}>{children()}</CoverContext.Provider>);
  return {
    cover: () => setOn(true),
    restart: () => {
      setOn(false);
      setRestarts((count) => count + 1);
      settle();
    },
  };
}

const options = [
  { value: "a", label: "Alpha" },
  { value: "b", label: "Beta" },
];

describe("a floating layer open when Start failed appeared", () => {
  it("keeps a select closed after the restart, with focus on its control", async () => {
    const { cover, restart } = covered(() => <Select label="Letter" value="a" options={options} onChange={() => undefined} />);
    const user = person();
    const trigger = screen.getByRole("button", { name: /^Letter/ });
    await user.click(trigger);
    expect(screen.getByRole("listbox")).toBeTruthy();

    cover();
    settle();
    restart();

    expect(screen.queryByRole("listbox")).toBeNull();
    expect(document.activeElement).toBe(trigger);
  });

  it("keeps a split button's menu closed after the restart, with focus on its toggle", async () => {
    const { cover, restart } = covered(() => <SplitButton label="Go" onClick={() => undefined} alternatives={[{ label: "Go later", onSelect: () => undefined }]} />);
    const user = person();
    const toggle = screen.getByRole("button", { name: "More ways to go" });
    await user.click(toggle);
    expect(screen.getByRole("menu")).toBeTruthy();

    cover();
    settle();
    restart();

    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(toggle);
  });

  it("keeps a popover closed after the restart, with focus on its trigger", async () => {
    const [isOpen, setOpen] = createSignal(false);
    const { cover, restart } = covered(() => (
      <Popover label="Filter" trigger="Filter" isOpen={isOpen()} onOpenChange={setOpen}>
        <p>Inside</p>
      </Popover>
    ));
    const user = person();
    const trigger = screen.getByRole("button", { name: "Filter" });
    await user.click(trigger);
    expect(screen.getByText("Inside")).toBeTruthy();

    cover();
    settle();
    restart();

    expect(screen.queryByText("Inside")).toBeNull();
    expect(isOpen()).toBe(false);
    expect(document.activeElement).toBe(trigger);
  });

  it("keeps a context menu closed after the restart, with focus on what had it", async () => {
    const [anchor, setAnchor] = createSignal<{ x: number; y: number; width: number; height: number } | null>(null);
    const { cover, restart } = covered(() => (
      <>
        <button type="button">Row</button>
        <Menu label="Row actions" anchor={anchor()} groups={[[{ id: "x", label: "Do it" }]]} onSelect={() => undefined} onClose={() => setAnchor(null)} />
      </>
    ));
    const row = screen.getByRole("button", { name: "Row" });
    row.focus();
    setAnchor({ x: 10, y: 10, width: 0, height: 0 });
    settle();
    expect(screen.getByRole("menu")).toBeTruthy();

    cover();
    settle();
    restart();

    expect(screen.queryByRole("menu")).toBeNull();
    expect(anchor()).toBeNull();
    expect(document.activeElement).toBe(row);
  });
});
