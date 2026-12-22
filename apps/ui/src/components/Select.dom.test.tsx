import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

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
});
