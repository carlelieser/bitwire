import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { recordingEngine, refusedAt } from "../testing/signIn";
import { restart, saveSignIn } from "./save";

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

    expect(outcome.step === "refused" && outcome.refusal.place).toBe("password");
    expect(methods()).toEqual(["job.update"]);
  });

  it("tells a saved sign-in whose retry failed apart from a refusal, with the engine's reason", async () => {
    const { api } = recordingEngine({ "job.retry": new EngineError({ code: 1102, message: "the job is not failed" }) });

    expect(await saveSignIn(api, "j1", CREDENTIALS)).toEqual({ step: "notRestarted", reason: "the job is not failed" });
  });
});

describe("restart", () => {
  it("retries the job and sends no credentials", async () => {
    const { api, calls } = recordingEngine();

    expect(await restart(api, "j1")).toEqual({ step: "restarted" });
    expect(calls).toEqual([{ method: "job.retry", params: { ids: ["j1"] } }]);
  });
});
