import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { isUnavailable, person } from "../testing/user";
import { SplitButton } from "./SplitButton";

function draw(isDisabled: boolean) {
  const onClick = vi.fn();
  render(() => <SplitButton label="Go" disabled={isDisabled} describedBy="why" onClick={onClick} alternatives={[]} />);
  return { onClick, button: screen.getByRole("button", { name: "Go" }) };
}

describe("a split button that is unavailable", () => {
  it("is announced as unavailable, stays focusable, and does nothing on a click or a key", async () => {
    const { onClick, button } = draw(true);
    const user = person();

    expect(isUnavailable(button)).toBe(true);
    expect(button.hasAttribute("disabled")).toBe(false);
    expect(button.getAttribute("aria-describedby")).toBe("why");
    await user.click(button);
    await user.keyboard("{Enter} ");

    expect(document.activeElement).toBe(button);
    expect(onClick).not.toHaveBeenCalled();
  });

  it("acts on a click when it is available", async () => {
    const { onClick, button } = draw(false);

    await person().click(button);

    expect(isUnavailable(button)).toBe(false);
    expect(onClick).toHaveBeenCalledTimes(1);
  });
});
