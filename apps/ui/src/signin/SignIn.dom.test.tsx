import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { asked, refusedAt, signInError } from "../testing/signIn";
import { fill, open, PASSWORD_ERROR, sheet } from "../testing/signInSheet";
import { person, settleReads } from "../testing/user";

/** The realm is boxed under its label, on a line of its own, and the line that names the receiver is the link's origin alone. */
function expectRealmApart(realm: string): void {
  const box = sheet().querySelector(".signin-realm-text");
  expect(box?.tagName).toBe("CODE");
  expect(box?.textContent).toBe(realm);
  expect(box?.closest(".signin-realm")?.textContent).toBe(`The site calls this:${realm}`);
  expect(box?.closest(".signin-line, .signin-site, strong, b")).toBeNull();
  expect([...sheet().querySelectorAll(".signin-line")].map((line) => line.textContent)).toEqual(["Bitwire will send this to https://files.example.com."]);
}

describe("the Sign in sheet's content", () => {
  it("says the link's own site receives the sign-in, and asks for a user name and password for Digest and Basic", async () => {
    await open(PASSWORD_ERROR);

    expect(sheet().textContent).toContain("Bitwire will send this to https://files.example.com.");
    expect(screen.getByLabelText("User name")).toBeTruthy();
    expect(screen.getByLabelText("Password")).toBeTruthy();
    expect(screen.queryByLabelText("Token")).toBeNull();
  });

  it("asks for a token when Bearer is all that is offered", async () => {
    await open(signInError("sign_in_needed", asked(["bearer"])));

    expect(screen.getByLabelText("Token")).toBeTruthy();
    expect(screen.queryByLabelText("User name")).toBeNull();
  });

  it("lets the person choose a user name and password or a token when Bearer and Basic are both offered", async () => {
    await open(signInError("sign_in_needed", asked(["bearer", "basic"])));
    const choices = () => screen.getAllByRole("radio").map((choice) => choice.closest(".bw-segment")?.textContent);

    expect(choices()).toEqual(["User name and password", "Bearer token"]);
    expect(screen.getByLabelText("User name")).toBeTruthy();
    await person().click(screen.getByText("Bearer token"));

    expect(screen.getByLabelText("Token")).toBeTruthy();
    expect(screen.queryByLabelText("User name")).toBeNull();
  });

  it("offers no choice when only one kind is offered", async () => {
    await open(PASSWORD_ERROR);

    expect(screen.queryByRole("radio")).toBeNull();
  });

  it("shows a realm that is markup as the text it is", async () => {
    await open(signInError("sign_in_needed", asked(["basic"], "<img src=x onerror=alert(1)>")));

    expect(sheet().textContent).toContain("<img src=x onerror=alert(1)>");
    expect(document.querySelector("img")).toBeNull();
  });

  it("shows a realm that imitates the sheet's own words only as the site's words, apart from who receives the sign-in", async () => {
    await open(signInError("sign_in_needed", asked(["basic"], "Bitwire will send this to https://bank.example.")));

    expectRealmApart("Bitwire will send this to https://bank.example.");
  });

  it("shows a realm that looks like a site only as the site's words", async () => {
    await open(signInError("sign_in_needed", asked(["basic"], "https://bank.example")));

    expectRealmApart("https://bank.example");
  });

  it("names the https upgrade that asked beside the http link that receives the sign-in", async () => {
    await open(signInError("sign_in_needed", asked(["basic"], undefined, "https://files.example.com")), {}, "http://files.example.com/a.iso");

    expect(sheet().textContent).toContain("Bitwire will send this to http://files.example.com.");
    expect(sheet().textContent).toContain("https://files.example.com asked for it: the same site over https.");
    expect(sheet().textContent).not.toContain("won't receive");
  });

  it("names no other site when the link's own site asked", async () => {
    await open(PASSWORD_ERROR);

    expect(sheet().textContent).not.toContain("asked for it");
    expect(screen.queryByRole("status")).toBeNull();
  });
});

describe("the Sign in sheet over an http link", () => {
  const plain = () => open(signInError("sign_in_needed", asked(["basic"], undefined, "http://files.example.com")), {}, "http://files.example.com/a.iso");

  it("warns that anyone on the network could read the sign-in, and sends nothing until that is allowed", async () => {
    const { methods } = await plain();
    await fill("ann", "pw");

    expect(screen.getByRole("status").textContent).toBe("This link uses http, so anyone on the network could read the sign-in. It is sent only if you choose Allow sending it unencrypted.");
    expect((screen.getByRole("button", { name: "Sign in" }) as HTMLButtonElement).disabled).toBe(true);
    await person().keyboard("{Enter}");
    await settleReads();
    expect(methods()).toEqual([]);
  });

  it("sends the permission with the credentials once it is given", async () => {
    const { calls } = await plain();
    await fill("ann", "pw");

    await person().click(screen.getByRole("checkbox", { name: "Allow sending it unencrypted" }));
    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();

    expect(calls[0]?.params).toEqual({ id: "j1", credentials: { scheme: "password", userName: "ann", password: "pw", allowUnencrypted: true } });
  });
});

describe("saving a sign-in", () => {
  it("updates the job with the credentials, then retries it, then closes", async () => {
    const { calls, onClose } = await open(PASSWORD_ERROR);
    await fill("ann", "s3cret");

    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();

    expect(calls).toEqual([
      { method: "job.update", params: { id: "j1", credentials: { scheme: "password", userName: "ann", password: "s3cret" } } },
      { method: "job.retry", params: { ids: ["j1"] } },
    ]);
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("sends the kind the person chose of two offered", async () => {
    const { calls } = await open(signInError("sign_in_needed", asked(["basic", "bearer"])));
    await person().click(screen.getByText("Bearer token"));
    await person().type(screen.getByLabelText("Token"), "abc.def");

    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();

    expect(calls[0]?.params).toEqual({ id: "j1", credentials: { scheme: "bearer", token: "abc.def" } });
  });

  it("sends a token as a bearer sign-in", async () => {
    const { calls } = await open(signInError("sign_in_needed", asked(["bearer"])));
    await person().type(screen.getByLabelText("Token"), "abc.def");

    await person().keyboard("{Enter}");
    await settleReads();

    expect(calls[0]?.params).toEqual({ id: "j1", credentials: { scheme: "bearer", token: "abc.def" } });
  });

  it("does not send without a user name", async () => {
    const { methods } = await open(PASSWORD_ERROR);

    expect((screen.getByRole("button", { name: "Sign in" }) as HTMLButtonElement).disabled).toBe(true);
    await person().keyboard("{Enter}");
    await settleReads();
    expect(methods()).toEqual([]);
  });

  it("keeps the sheet open, retries nothing, and says where when the update is refused", async () => {
    const { methods, onClose } = await open(PASSWORD_ERROR, { "job.update": refusedAt("credentials.userName") });
    await fill("a:b", "pw");

    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();

    const field = screen.getByLabelText("User name");
    expect(field.getAttribute("aria-invalid")).toBe("true");
    const message = document.getElementById(field.getAttribute("aria-describedby") ?? "");
    expect(message?.textContent).toContain("This user name can't be used");
    expect(message?.textContent).not.toContain("the engine's own words");
    expect(methods()).toEqual(["job.update"]);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("shows a refusal that names no field at the top of the sheet", async () => {
    await open(PASSWORD_ERROR, { "job.update": new EngineError({ code: 1001, message: "the engine is shutting down" }) });
    await fill("ann", "pw");

    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();

    const first = sheet().querySelector(".bw-sheet-body")?.firstElementChild;
    expect(first?.getAttribute("role")).toBe("alert");
    expect(first?.textContent).toBe("the engine is shutting down");
  });

  it("clears a field's refusal when the field is edited", async () => {
    await open(PASSWORD_ERROR, { "job.update": refusedAt("credentials.userName") });
    await fill("a:b", "pw");
    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();

    await person().type(screen.getByLabelText("User name"), "x");

    expect(screen.getByLabelText("User name").getAttribute("aria-invalid")).toBe("false");
  });

  it("says the sign-in is saved and the download not restarted when only the retry failed, and offers only the retry", async () => {
    const { methods } = await open(PASSWORD_ERROR, { "job.retry": new EngineError({ code: 1102, message: "the queue is stopping" }) });
    await fill("ann", "pw");

    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();

    expect(screen.getByRole("alert").textContent).toBe("The sign-in is saved, but the download wasn't restarted: the queue is stopping. Retry tries it again.");
    expect(screen.queryByLabelText("User name")).toBeNull();
    expect(screen.queryByLabelText("Password")).toBeNull();
    expect(screen.queryByRole("button", { name: "Sign in" })).toBeNull();
    await person().click(screen.getByRole("button", { name: "Retry" }));
    await settleReads();
    expect(methods()).toEqual(["job.update", "job.retry", "job.retry"]);
  });

  it("keeps the focus in the sheet once the fields go, and closes as saved on Escape, so the alert does not ask for the sign-in again", async () => {
    const { onClose } = await open(PASSWORD_ERROR, { "job.retry": new EngineError({ code: 1102, message: "the queue is stopping" }) });
    await fill("ann", "pw");
    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();

    expect(document.activeElement?.textContent).toContain("The sign-in is saved");
    await person().keyboard("{Escape}");

    expect(onClose).toHaveBeenCalledWith(true);
  });

});

