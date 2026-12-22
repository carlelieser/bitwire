import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { asked, signInError } from "../testing/signIn";
import { fill, open, sheet } from "../testing/signInSheet";
import { person } from "../testing/user";

/** What a screen reader reads as an element's description: the text of each element its `aria-describedby` names. */
function described(element: Element): string {
  const ids = element.getAttribute("aria-describedby")?.split(" ") ?? [];
  return ids.map((id) => document.getElementById(id)?.textContent ?? "").join(" ");
}

const signInButton = () => screen.getByRole("button", { name: "Sign in" });

describe("what the Sign in sheet announces", () => {
  it("describes the dialog with who receives the sign-in and the server's words, read as it opens", async () => {
    await open(signInError("sign_in_needed", asked(["basic"], "Ann's files")));

    const description = described(sheet());
    expect(description).toContain("Bitwire will send this to https://files.example.com.");
    expect(description).toContain("The site calls this:Ann's files");
  });

  it("describes the dialog with the https upgrade that asked and the warning about an http link", async () => {
    await open(signInError("sign_in_needed", asked(["basic"], undefined, "https://files.example.com")), {}, "http://files.example.com/a.iso");

    const description = described(sheet());
    expect(description).toContain("https://files.example.com asked for it: the same site over https.");
    expect(description).toContain("This link uses http, so anyone on the network could read the sign-in.");
  });

  it("tells why Sign in is off over an http link, naming the box, until the box is on", async () => {
    await open(signInError("sign_in_needed", asked(["basic"], undefined, "http://files.example.com")), {}, "http://files.example.com/a.iso");
    await fill("ann", "pw");

    expect((signInButton() as HTMLButtonElement).disabled).toBe(true);
    expect(described(signInButton())).toBe("Sign in stays off until “Allow sending it unencrypted” is on.");
    await person().click(screen.getByRole("checkbox", { name: "Allow sending it unencrypted" }));

    expect((signInButton() as HTMLButtonElement).disabled).toBe(false);
    expect(signInButton().hasAttribute("aria-describedby")).toBe(false);
  });

  it("gives an https link's Sign in no such reason", async () => {
    await open(signInError("sign_in_needed", asked(["basic"])));

    expect(signInButton().hasAttribute("aria-describedby")).toBe(false);
  });
});
