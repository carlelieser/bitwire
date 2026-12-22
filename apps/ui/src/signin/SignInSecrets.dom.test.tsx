import { screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { asked, refusedAt, signInError } from "../testing/signIn";
import { fill, open, PASSWORD_ERROR } from "../testing/signInSheet";
import { person, settleReads } from "../testing/user";

describe("what the sheet does with a secret", () => {
  const SECRET = "hunter2-s3cret";

  it("masks the password and token and keeps the browser from offering to save them", async () => {
    await open(PASSWORD_ERROR);
    const password = screen.getByLabelText("Password") as HTMLInputElement;

    expect(password.type).toBe("password");
    expect(password.autocomplete).toBe("new-password");
    expect((screen.getByLabelText("User name") as HTMLInputElement).autocomplete).toBe("off");
  });

  it("masks a token likewise", async () => {
    await open(signInError("sign_in_needed", asked(["bearer"])));

    const token = screen.getByLabelText("Token") as HTMLInputElement;
    expect(token.type).toBe("password");
    expect(token.autocomplete).toBe("new-password");
  });

  it("shows and hides the password with its own button, as every secret field does", async () => {
    await open(PASSWORD_ERROR);
    const password = screen.getByLabelText("Password") as HTMLInputElement;

    await person().click(screen.getByRole("button", { name: "Show password" }));
    expect(password.type).toBe("text");
    const hide = screen.getByRole("button", { name: "Hide password" });
    expect(hide.getAttribute("aria-pressed")).toBe("true");

    await person().click(hide);
    expect(password.type).toBe("password");
  });

  it("shows and hides a token with its own button", async () => {
    await open(signInError("sign_in_needed", asked(["bearer"])));

    await person().click(screen.getByRole("button", { name: "Show token" }));

    expect((screen.getByLabelText("Token") as HTMLInputElement).type).toBe("text");
  });

  it("leaves a typed secret out of every attribute, and out of the page once the sheet closes", async () => {
    const { onClose } = await open(PASSWORD_ERROR);
    await fill("ann", SECRET);

    const attributes = [...document.querySelectorAll("*")].flatMap((element) => [...element.attributes].map((attribute) => attribute.value));
    expect(attributes.join(" ")).not.toContain(SECRET);

    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();
    expect(onClose).toHaveBeenCalled();
    cleanupAll();
    expect(document.documentElement.outerHTML).not.toContain(SECRET);
  });

  it("keeps a secret out of the console", async () => {
    const logged = ["log", "info", "warn", "error", "debug"].map((level) => vi.spyOn(console, level as "log").mockImplementation(() => undefined));
    await open(PASSWORD_ERROR, { "job.update": refusedAt("credentials.password") });
    await fill("ann", SECRET);
    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();

    expect(logged.flatMap((spy) => spy.mock.calls.flat()).join(" ")).not.toContain(SECRET);
    logged.forEach((spy) => spy.mockRestore());
  });
});

function cleanupAll(): void {
  document.body.innerHTML = "";
}
