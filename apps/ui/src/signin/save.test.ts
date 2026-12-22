import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { recordingEngine, refusedAt } from "../testing/signIn";
import { refusalOf, restart, saveSignIn } from "./save";

const CREDENTIALS = { scheme: "password", userName: "ann", password: "pw" } as const;

describe("saveSignIn", () => {
  it("gives the credentials to the job and then retries it, once each", async () => {
    const { api, calls } = recordingEngine();

    expect(await saveSignIn(api, "j1", CREDENTIALS)).toEqual({ step: "restarted" });

    expect(calls).toEqual([
      { method: "job.update", params: { id: "j1", credentials: CREDENTIALS } },
      { method: "job.retry", params: { ids: ["j1"] } },
    ]);
  });

  it("retries nothing when the update is refused, and says where", async () => {
    const { api, methods } = recordingEngine({ "job.update": refusedAt("credentials.password") });

    const outcome = await saveSignIn(api, "j1", CREDENTIALS);

    expect(outcome).toEqual({ step: "refused", refusal: { refusals: { credentials: { text: expect.stringContaining("This password can't be used"), signIn: "password" } } } });
    expect(methods()).toEqual(["job.update"]);
  });

  it("tells a saved sign-in whose retry failed apart from a refusal, with the engine's reason", async () => {
    const { api } = recordingEngine({ "job.retry": new EngineError({ code: 1102, message: "the job is not failed" }) });

    expect(await saveSignIn(api, "j1", CREDENTIALS)).toEqual({ step: "notRestarted", reason: "the job is not failed" });
  });
});

describe("refusalOf", () => {
  it("words a refused credential under the sign-in, by its path", () => {
    expect(refusalOf(refusedAt("credentials.userName"))).toEqual({ refusals: { credentials: { text: expect.stringContaining("This user name can't be used"), signIn: "userName" } } });
  });

  it("words a locked keychain for the top of the sheet", () => {
    const locked = new EngineError({ code: 1301, message: "keychain locked", data: { kind: "storage", error: { kind: "storage", detail: "credentials_unavailable" } } });

    expect(refusalOf(locked)).toEqual({ text: "Bitwire couldn't reach the system keychain to keep the sign-in. Unlock it, then try again." });
  });

  it("gives any other refusal as the engine's reason", () => {
    expect(refusalOf(new EngineError({ code: 1001, message: "the engine is shutting down" }))).toEqual({ text: "the engine is shutting down" });
  });
});

describe("restart", () => {
  it("retries the job and sends no credentials", async () => {
    const { api, calls } = recordingEngine();

    expect(await restart(api, "j1")).toEqual({ step: "restarted" });
    expect(calls).toEqual([{ method: "job.retry", params: { ids: ["j1"] } }]);
  });
});
