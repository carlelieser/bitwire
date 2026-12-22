import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { person } from "../testing/user";
import { SecretInput } from "./SecretInput";

function open() {
  const user = person();
  render(() => <SecretInput label="Cookies" value="session=1" isInvalid={false} onInput={() => undefined} />);
  return user;
}

describe("secret field by keyboard", () => {
  it("is masked, and its show button is next in the tab order", async () => {
    const user = open();
    await user.tab();
    expect(document.activeElement).toBe(screen.getByLabelText("Cookies"));
    expect(document.activeElement?.getAttribute("type")).toBe("password");

    await user.tab();

    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Show cookies" }));
  });

  it("shows the value on Enter and hides it on Space, keeping focus on the button", async () => {
    const user = open();
    screen.getByRole("button", { name: "Show cookies" }).focus();

    await user.keyboard("{Enter}");
    const hide = screen.getByRole("button", { name: "Hide cookies" });
    expect(hide.getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByLabelText("Cookies").getAttribute("type")).toBe("text");
    expect(document.activeElement).toBe(hide);

    await user.keyboard(" ");
    expect(screen.getByLabelText("Cookies").getAttribute("type")).toBe("password");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Show cookies" }));
  });
});
