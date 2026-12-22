import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createSignal, Show } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import type { JobErrorView } from "../engine/rpc.gen";
import { EngineError } from "../engine/errors";
import { failedJob, recordingEngine, refusedAt, signInError } from "../testing/signIn";
import { person, settle, settleReads } from "../testing/user";
import { SignIn } from "./SignIn";

const PASSWORD_ERROR = signInError("sign_in_needed", ["digest", "basic"], "Ann's files");

async function open(error: JobErrorView, failures: Record<string, unknown> = {}, input?: string) {
  const engine = recordingEngine(failures);
  const onClose = vi.fn();
  render(() => <SignIn api={engine.api} job={failedJob(error, input)} onClose={onClose} />);
  await settleReads();
  settle();
  return { ...engine, onClose };
}

/** The sheet's content; a sheet that opens already open is named as an alert dialog, so it is not asked for by role. */
const sheet = () => document.querySelector(".bw-sheet") as HTMLElement;

async function fill(userName: string, password: string) {
  await person().type(screen.getByLabelText("User name"), userName);
  await person().type(screen.getByLabelText("Password"), password);
}

describe("the Sign in sheet's content", () => {
  it("names the site that asked and its realm, and asks for a user name and password for Digest and Basic", async () => {
    await open(PASSWORD_ERROR);

    expect(sheet().textContent).toContain("https://files.example.com asks for a sign-in for “Ann's files”.");
    expect(screen.getByLabelText("User name")).toBeTruthy();
    expect(screen.getByLabelText("Password")).toBeTruthy();
    expect(screen.queryByLabelText("Token")).toBeNull();
  });

  it("asks for a token when Bearer is all that is offered", async () => {
    await open(signInError("sign_in_needed", ["bearer"]));

    expect(screen.getByLabelText("Token")).toBeTruthy();
    expect(screen.queryByLabelText("User name")).toBeNull();
  });

  it("asks for a user name and password when Bearer and Basic are both offered", async () => {
    await open(signInError("sign_in_needed", ["bearer", "basic"]));

    expect(screen.getByLabelText("User name")).toBeTruthy();
    expect(screen.queryByLabelText("Token")).toBeNull();
  });

  it("shows a realm that is markup as the text it is", async () => {
    await open(signInError("sign_in_needed", ["basic"], "<img src=x onerror=alert(1)>"));

    expect(sheet().textContent).toContain("“<img src=x onerror=alert(1)>”");
    expect(document.querySelector("img")).toBeNull();
  });

  it("warns when another site than the download's own asked", async () => {
    await open(signInError("sign_in_needed", ["basic"], undefined, "https://cdn.example.net"));

    expect(screen.getByRole("status").textContent).toContain("This download comes from https://files.example.com, not https://cdn.example.net.");
  });

  it("says nothing of other sites when the site that asked is the download's", async () => {
    await open(PASSWORD_ERROR);

    expect(screen.queryByRole("status")).toBeNull();
  });
});

describe("the Sign in sheet over an http link", () => {
  const plain = () => open(signInError("sign_in_needed", ["basic"], undefined, "http://files.example.com"), {}, "http://files.example.com/a.iso");

  it("warns that anyone on the network could read the sign-in, and sends nothing until that is allowed", async () => {
    const { methods } = await plain();
    await fill("ann", "pw");

    expect(screen.getByRole("status").textContent).toContain("This link isn't encrypted.");
    expect((screen.getByRole("button", { name: "Sign in" }) as HTMLButtonElement).disabled).toBe(true);
    await person().keyboard("{Enter}");
    await settleReads();
    expect(methods()).toEqual([]);
  });

  it("sends the permission with the credentials once it is given", async () => {
    const { calls } = await plain();
    await fill("ann", "pw");

    await person().click(screen.getByRole("checkbox", { name: "Send it without encryption" }));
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

  it("sends a token as a bearer sign-in", async () => {
    const { calls } = await open(signInError("sign_in_needed", ["bearer"]));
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

  it("clears a field's refusal when the field is edited", async () => {
    await open(PASSWORD_ERROR, { "job.update": refusedAt("credentials.userName") });
    await fill("a:b", "pw");
    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();

    await person().type(screen.getByLabelText("User name"), "x");

    expect(screen.getByLabelText("User name").getAttribute("aria-invalid")).toBe("false");
  });

  it("says the sign-in is saved when only the retry failed, and sends the update again, not a second retry loop", async () => {
    const { methods } = await open(PASSWORD_ERROR, { "job.retry": new EngineError({ code: 1102, message: "x" }) });
    await fill("ann", "pw");

    await person().click(screen.getByRole("button", { name: "Sign in" }));
    await settleReads();

    expect(screen.getByRole("alert").textContent).toContain("saved the sign-in but couldn't retry");
    expect(methods()).toEqual(["job.update", "job.retry"]);
  });
});

describe("the Sign in sheet's keyboard", () => {
  it("starts in the first field, saves on Enter, and not on the Enter that ends a composition", async () => {
    const { methods } = await open(PASSWORD_ERROR);
    const user = screen.getByLabelText("User name");
    await fill("ann", "pw");

    fireEvent.keyDown(user, { key: "Enter", isComposing: true });
    fireEvent.keyDown(user, { key: "Enter", keyCode: 229 });
    await settleReads();
    expect(methods()).toEqual([]);

    await person().keyboard("{Enter}");
    await settleReads();
    expect(methods()).toEqual(["job.update", "job.retry"]);
  });

  it("focuses the user name on opening", async () => {
    await open(PASSWORD_ERROR);

    expect(document.activeElement).toBe(screen.getByLabelText("User name"));
  });

  it("closes on Escape without sending anything", async () => {
    const { methods, onClose } = await open(PASSWORD_ERROR);
    await fill("ann", "pw");

    await person().keyboard("{Escape}");

    expect(onClose).toHaveBeenCalledOnce();
    expect(methods()).toEqual([]);
  });
});

describe("where the focus goes", () => {
  function Pane() {
    const [isOpen, setOpen] = createSignal(false);
    const engine = recordingEngine();
    return (
      <aside class="detail-pane" tabIndex={-1} aria-label="Pane">
        <button type="button" onClick={() => setOpen(true)}>
          Open
        </button>
        <Show when={isOpen()}>
          <SignIn api={engine.api} job={failedJob(PASSWORD_ERROR)} onClose={() => setOpen(false)} />
        </Show>
      </aside>
    );
  }

  it("returns to the action that opened the sheet when it is closed unsaved", async () => {
    render(() => <Pane />);
    const opener = screen.getByRole("button", { name: "Open" });
    await person().click(opener);
    await settleReads();
    settle();

    await person().keyboard("{Escape}");
    await settleReads();
    settle();

    expect(document.activeElement).toBe(opener);
  });

  it("goes to the pane around the action when the sign-in is saved, as the action goes with the failure", async () => {
    render(() => <Pane />);
    await person().click(screen.getByRole("button", { name: "Open" }));
    await settleReads();
    settle();
    await fill("ann", "pw");

    await person().keyboard("{Enter}");
    await settleReads();
    settle();

    expect(document.activeElement).toBe(screen.getByLabelText("Pane"));
  });
});

describe("what the sheet does with a secret", () => {
  const SECRET = "hunter2-s3cret";

  it("masks the password and token and keeps the browser from offering to save them", async () => {
    await open(PASSWORD_ERROR);
    const password = screen.getByLabelText("Password") as HTMLInputElement;

    expect(password.type).toBe("password");
    expect(password.autocomplete).toBe("new-password");
    expect((screen.getByLabelText("User name") as HTMLInputElement).autocomplete).toBe("off");
  });

  it("masks a token", async () => {
    await open(signInError("sign_in_needed", ["bearer"]));

    const token = screen.getByLabelText("Token") as HTMLInputElement;
    expect(token.type).toBe("password");
    expect(token.autocomplete).toBe("off");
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
