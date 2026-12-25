import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { person } from "../testing/user";
import { SegmentedControl } from "./SegmentedControl";

const OPTIONS = [
  { value: "one", label: "One" },
  { value: "two", label: "Two" },
] as const;

function show(extra: { disabled?: boolean; describedBy?: string } = {}) {
  const onChange = vi.fn();
  render(() => <SegmentedControl label="Pick" value="one" options={OPTIONS} onChange={onChange} {...extra} />);
  return { onChange, user: person() };
}

describe("the segmented control", () => {
  it("changes by click and by arrow key", async () => {
    const { onChange, user } = show();

    await user.click(screen.getByRole("radio", { name: "Two" }));
    expect(onChange).toHaveBeenLastCalledWith("two");

    screen.getByRole("radio", { name: "One" }).focus();
    await user.keyboard("{ArrowRight}");
    expect(onChange).toHaveBeenCalledTimes(2);
  });

  it("changes nothing when it is disabled, by click or by arrow key", async () => {
    const { onChange, user } = show({ disabled: true });

    await user.click(screen.getByRole("radio", { name: "Two" }));
    screen.getByRole("radio", { name: "One" }).focus();
    await user.keyboard("{ArrowRight}");

    expect(onChange).not.toHaveBeenCalled();
    expect((screen.getByRole("radio", { name: "One" }) as HTMLInputElement).disabled).toBe(true);
    expect(screen.getByRole("radiogroup").hasAttribute("data-disabled")).toBe(true);
  });

  it("points the group at the ids it is described by, and at none otherwise", () => {
    show({ describedBy: "note-a note-b" });
    expect(screen.getByRole("radiogroup").getAttribute("aria-describedby")).toBe("note-a note-b");
  });

  it("has no description when none is given", () => {
    show();
    expect(screen.getByRole("radiogroup").hasAttribute("aria-describedby")).toBe(false);
  });
});
