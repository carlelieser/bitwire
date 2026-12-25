import { render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import type { EngineApi, JobErrorView, JobView } from "../engine/rpc.gen";
import { asked, failedJob, recordingEngine, rowOf, signInError } from "../testing/signIn";
import { person, settle, settleReads } from "../testing/user";
import { Overview } from "./Overview";

function show(entry: JobView, api: EngineApi = recordingEngine().api, onCommand = vi.fn()) {
  render(() => <Overview api={api} row={rowOf(entry)} detail={undefined} queueName={undefined} onReveal={() => undefined} sizeBase={1000} isDisabled={false} onCommand={onCommand} />);
  return onCommand;
}

const actions = () => screen.getByRole("alert").querySelectorAll("button");
const actionNames = () => [...actions()].map((button) => button.textContent);

describe("the problem alert of a failed sign-in", () => {
  const offers = (error: JobErrorView) => {
    show(failedJob(error));
    return actionNames();
  };

  it("offers Sign in…, and not Retry, where the person can give the sign-in", () => {
    expect(offers(signInError("sign_in_needed", asked(["basic"])))).toEqual(["Sign in…"]);
  });

  it("offers Sign in… for a sign-in the server refused", () => {
    expect(offers(signInError("sign_in_rejected", asked(["basic"])))).toEqual(["Sign in…"]);
  });

  it("offers Sign in… for an auth_required with no detail that carries a challenge", () => {
    expect(offers(signInError(undefined))).toEqual(["Sign in…"]);
  });

  it("offers nothing, and says Bitwire can't answer, for an auth_required with no challenge", () => {
    expect(offers({ kind: "auth_required" })).toEqual([]);
    expect(screen.getByRole("alert").textContent).toContain("The server asked for a sign-in that Bitwire can't answer.");
  });

  it("offers nothing for credentials that may not go to the site that asked", () => {
    expect(offers(signInError("sign_in_not_sent", asked(["basic"], undefined, "https://cdn.example.net")))).toEqual([]);
  });

  it("offers nothing, and says the credentials only go to the download's own site, when a site it redirected to asked", () => {
    show(failedJob(signInError("sign_in_needed", asked(["basic"], "Bank", "https://bank.example")), "https://a.example/go"));

    expect(actionNames()).toEqual([]);
    expect(screen.getByRole("alert").textContent).toContain("Another site asked for a sign-in. This download's credentials only go to its own site.");
  });

  it("offers Sign in… for an http link that the same host asks of over https", () => {
    show(failedJob(signInError("sign_in_needed", asked(["basic"], undefined, "https://files.example.com")), "http://files.example.com/a.iso"));

    expect(actionNames()).toEqual(["Sign in…"]);
  });

  it("offers nothing for a proxy's sign-in, which is not a job's", () => {
    expect(offers({ kind: "auth_required", detail: "proxy_sign_in_needed" })).toEqual([]);
  });

  it("offers nothing when no scheme the server offered can be answered", () => {
    expect(offers(signInError("sign_in_needed", asked([])))).toEqual([]);
  });

  it("still offers Retry for another failure", () => {
    expect(offers({ kind: "network" })).toEqual(["Retry"]);
  });
});

describe("Sign in… in the problem alert", () => {
  it("opens the sheet, and gives the focus back to the action when it is closed", async () => {
    show(failedJob(signInError("sign_in_needed", asked(["basic"]))));
    const action = screen.getByRole("button", { name: "Sign in…" });

    await person().click(action);
    await settleReads();
    settle();
    expect(screen.getByLabelText("User name")).toBeTruthy();
    await person().keyboard("{Escape}");
    await settleReads();
    settle();

    expect(document.querySelector(".bw-sheet")).toBeNull();
    expect(document.activeElement).toBe(action);
  });

  it("is disabled while the engine is away", () => {
    render(() => <Overview api={recordingEngine().api} row={rowOf(failedJob(signInError("sign_in_needed", asked(["basic"]))))} detail={undefined} queueName={undefined} onReveal={() => undefined} sizeBase={1000} isDisabled onCommand={vi.fn()} />);

    expect((screen.getByRole("button", { name: "Sign in…" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("saves once and, when the server refuses what was given, says so and asks nothing again by itself", async () => {
    const engine = recordingEngine();
    const [entry, setEntry] = createSignal(failedJob(signInError("sign_in_needed", asked(["basic"]))));
    render(() => <Overview api={engine.api} row={rowOf(entry())} detail={undefined} queueName={undefined} onReveal={() => undefined} sizeBase={1000} isDisabled={false} onCommand={vi.fn()} />);
    await person().click(screen.getByRole("button", { name: "Sign in…" }));
    await settleReads();
    settle();
    await person().type(screen.getByLabelText("User name"), "ann");
    await person().type(screen.getByLabelText("Password"), "wrong");

    await person().keyboard("{Enter}");
    await settleReads();
    expect(document.querySelector(".bw-sheet")).toBeNull();
    setEntry({ ...entry(), state: "queued", error: undefined });
    await settleReads();
    expect(screen.queryByRole("alert")).toBeNull();
    setEntry({ ...entry(), state: "failed", error: signInError("sign_in_rejected", asked(["basic"])) });
    await settleReads();

    expect(screen.getByRole("alert").textContent).toContain("The server refused the sign-in.");
    expect(actionNames()).toEqual(["Sign in…"]);
    expect(document.querySelector(".bw-sheet")).toBeNull();
    expect(engine.methods()).toEqual(["job.update", "job.retry"]);
  });

  it("says the sign-in is saved, and offers Retry, when the sheet closes after saving it without restarting the download", async () => {
    const engine = recordingEngine({ "job.retry": new EngineError({ code: 1102, message: "the queue is stopping" }) });
    const onCommand = vi.fn();
    render(() => <Overview api={engine.api} row={rowOf(failedJob(signInError("sign_in_needed")))} detail={undefined} queueName={undefined} onReveal={() => undefined} sizeBase={1000} isDisabled={false} onCommand={onCommand} />);
    await person().click(screen.getByRole("button", { name: "Sign in…" }));
    await settleReads();
    settle();
    await person().type(screen.getByLabelText("User name"), "ann");
    await person().type(screen.getByLabelText("Password"), "pw");
    await person().keyboard("{Enter}");
    await settleReads();

    await person().keyboard("{Escape}");
    await settleReads();

    expect(screen.getByRole("alert").textContent).toContain("The sign-in is saved, but the download wasn't restarted.");
    await person().click(screen.getByRole("button", { name: "Retry" }));
    expect(onCommand).toHaveBeenCalledWith("retry");
  });

  it("closes the sheet when the job moves on without it", async () => {
    const [entry, setEntry] = createSignal(failedJob(signInError("sign_in_needed", asked(["basic"]))));
    render(() => <Overview api={recordingEngine().api} row={rowOf(entry())} detail={undefined} queueName={undefined} onReveal={() => undefined} sizeBase={1000} isDisabled={false} onCommand={vi.fn()} />);
    await person().click(screen.getByRole("button", { name: "Sign in…" }));
    await settleReads();
    settle();
    expect(document.querySelector(".bw-sheet")).not.toBeNull();

    setEntry({ ...entry(), state: "active", error: undefined });
    await settleReads();
    setEntry({ ...entry(), state: "failed", error: signInError("sign_in_needed", asked(["basic"])) });
    await settleReads();

    expect(document.querySelector(".bw-sheet")).toBeNull();
  });
});
