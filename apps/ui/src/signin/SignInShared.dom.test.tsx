import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { unencryptedWarning } from "../request/signIn";
import { asked, signInError } from "../testing/signIn";
import { fill, open, PASSWORD_ERROR } from "../testing/signInSheet";
import { person, settleReads } from "../testing/user";

const signInButton = () => screen.getByRole("button", { name: "Sign in" }) as HTMLButtonElement;

describe("the sign-in field the sheet shares with the add dialog and the editor", () => {
  it("sends a user name and password as typed, untrimmed", async () => {
    const { calls } = await open(PASSWORD_ERROR);
    await fill(" ann ", " pw ");

    await person().click(signInButton());
    await settleReads();

    expect(calls[0]?.params).toEqual({ id: "j1", credentials: { scheme: "password", userName: " ann ", password: " pw " } });
  });

  it("waits for a password as well as a user name, and Enter in the user name moves to the password", async () => {
    const { methods } = await open(PASSWORD_ERROR);
    await person().type(screen.getByLabelText("User name"), "ann");

    expect(signInButton().disabled).toBe(true);
    await person().keyboard("{Enter}");
    await settleReads();

    expect(document.activeElement).toBe(screen.getByLabelText("Password"));
    expect(methods()).toEqual([]);
  });

  it("offers neither choice nor password where the server takes a token only", async () => {
    await open(signInError("sign_in_needed", asked(["bearer"])));

    expect(screen.queryByRole("radio")).toBeNull();
    expect(screen.queryByLabelText("User name")).toBeNull();
    expect(screen.getByLabelText("Token")).toBeTruthy();
  });

  it("shows the http warning once, in the sheet's description, and the box names it", async () => {
    await open(signInError("sign_in_needed", asked(["basic"], undefined, "http://files.example.com")), {}, "http://files.example.com/a.iso");

    const warnings = screen.getAllByText(unencryptedWarning());
    expect(warnings).toHaveLength(1);
    const box = screen.getByRole("checkbox", { name: "Allow sending it unencrypted" });
    expect(document.getElementById(box.getAttribute("aria-describedby") ?? "")?.textContent).toBe(unencryptedWarning());
  });
});
