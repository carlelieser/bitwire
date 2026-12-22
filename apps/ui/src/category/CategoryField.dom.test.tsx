import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { FALLBACK_CATEGORIES } from "../categories/list";
import { CategoryField } from "./CategoryField";

const field = (refusal?: string) => (
  <CategoryField items={FALLBACK_CATEGORIES.items} value="@automatic" automatic="documents" refusal={refusal} onChange={() => undefined} />
);
const trigger = () => screen.getByRole("button", { name: /^Category/ });
const describing = () => document.getElementById(trigger().getAttribute("aria-describedby")?.split(" ").at(-1) ?? "");

describe("the Category field's message", () => {
  it("is tied to the control: the hint describes it", () => {
    render(() => field());

    expect(describing()?.textContent).toBe("Chosen from the name and type of the file.");
    expect(trigger().getAttribute("aria-invalid")).toBe("false");
  });

  it("is tied to the control: a refusal describes it and marks it invalid", () => {
    render(() => field("This category no longer exists. Choose another, or Automatic."));

    expect(describing()?.textContent).toBe("This category no longer exists. Choose another, or Automatic.");
    expect(trigger().getAttribute("aria-invalid")).toBe("true");
  });
});
