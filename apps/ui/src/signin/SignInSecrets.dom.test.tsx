import { render, screen } from "@solidjs/testing-library";
import { createSignal, Show } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { asked, failedJob, recordingEngine, refusedAt, signInError } from "../testing/signIn";
import { fill, open, PASSWORD_ERROR } from "../testing/signInSheet";
import { person, settle, settleReads } from "../testing/user";
import { SignIn } from "./SignIn";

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

  it("leaves a typed secret out of every attribute while the sheet is open", async () => {
    await open(PASSWORD_ERROR);
    await fill("ann", SECRET);

    const attributes = [...document.querySelectorAll("*")].flatMap((element) => [...element.attributes].map((attribute) => attribute.value));
    expect(attributes.join(" ")).not.toContain(SECRET);
  });

  it("leaves no trace of a typed secret in the live page once the saved sheet is gone", async () => {
    render(() => <Host />);
    await person().click(screen.getByRole("button", { name: "Open" }));
    await settleReads();
    settle();
    await fill("ann", SECRET);
    expect(placesHolding(SECRET)).toEqual(["an input's value"]);

    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();
    settle();

    expect(document.querySelector(".bw-sheet")).toBeNull();
    expect(placesHolding(SECRET)).toEqual([]);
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

/** The detail pane's way of holding the sheet: mounted while open, gone once it closes. */
function Host() {
  const [isOpen, setOpen] = createSignal(false);
  return (
    <div class="detail-pane" tabIndex={-1}>
      <button type="button" onClick={() => setOpen(true)}>
        Open
      </button>
      <Show when={isOpen()}>
        <SignIn api={recordingEngine().api} job={failedJob(PASSWORD_ERROR)} onClose={() => setOpen(false)} />
      </Show>
    </div>
  );
}

/** Where in the live document a text is held: the markup (portals included, as they hang off the body), its text, or a field's value. */
function placesHolding(text: string): string[] {
  const fields = [...document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>("input, textarea")];
  const places: [string, boolean][] = [
    ["the markup", document.documentElement.outerHTML.includes(text)],
    ["the text", document.documentElement.textContent?.includes(text) === true],
    ["an input's value", fields.some((field) => field.value.includes(text))],
  ];
  return places.filter(([, isHeld]) => isHeld).map(([place]) => place);
}
