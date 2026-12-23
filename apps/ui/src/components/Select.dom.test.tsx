import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { person, settleReads } from "../testing/user";
import { Select } from "./Select";

const options = [
  { value: "a", label: "Alpha" },
  { value: "b", label: "Beta" },
];

describe("the select's trigger", () => {
  it("names the message that describes it and says when its value is not valid", () => {
    render(() => <Select label="Letter" value="a" options={options} describedBy="letter-message" invalid={true} onChange={() => undefined} />);

    const trigger = screen.getByRole("button", { name: /^Letter/ });

    expect(trigger.getAttribute("aria-describedby")).toContain("letter-message");
    expect(trigger.getAttribute("aria-invalid")).toBe("true");
  });

  it("says nothing of either when it is given neither", () => {
    render(() => <Select label="Letter" value="a" options={options} onChange={() => undefined} />);

    const trigger = screen.getByRole("button", { name: /^Letter/ });

    expect(trigger.hasAttribute("aria-describedby")).toBe(false);
    expect(trigger.hasAttribute("aria-invalid")).toBe(false);
  });

  it("reads the label of a choice whose value is empty, as for none chosen yet", () => {
    render(() => <Select label="Letter" value="" options={[{ value: "", label: "Choose…" }, ...options]} onChange={() => undefined} />);

    expect(screen.getByRole("button", { name: /^Letter/ }).textContent).toBe("Choose…");
  });
});

describe("the open list", () => {
  async function open() {
    const user = person();
    render(() => <Select label="Letter" value="a" options={options} onChange={() => undefined} />);
    screen.getByRole("button", { name: /^Letter/ }).focus();
    await user.keyboard("{Enter}");
    await settleReads();
    return () => document.activeElement?.textContent;
  }

  it("jumps to the choice a letter begins, as a control for this test", async () => {
    const focused = await open();
    expect(focused()).toBe("Alpha");

    fireEvent.keyDown(document.activeElement as Element, { key: "b" });

    expect(focused()).toBe("Beta");
  });

  it("does not jump for a key an input method is composing with", async () => {
    const focused = await open();

    fireEvent.keyDown(document.activeElement as Element, { key: "b", isComposing: true });
    fireEvent.keyDown(document.activeElement as Element, { key: "b", keyCode: 229 });

    expect(focused()).toBe("Alpha");
  });
});
