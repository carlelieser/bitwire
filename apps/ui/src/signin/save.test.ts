import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { recordingEngine, refusedAt } from "../testing/signIn";
import { saveSignIn } from "./save";

const CREDENTIALS = { scheme: "password", userName: "ann", password: "pw" } as const;

describe("saveSignIn", () => {
  it("gives the credentials to the job and then retries it, once each", async () => {
    const { api, calls } = recordingEngine();

    expect(await saveSignIn(api, "j1", CREDENTIALS)).toBeUndefined();

    expect(calls).toEqual([
      { method: "job.update", params: { id: "j1", credentials: CREDENTIALS } },
      { method: "job.retry", params: { ids: ["j1"] } },
    ]);
  });

  it("retries nothing when the update is refused, and says where", async () => {
    const { api, methods } = recordingEngine({ "job.update": refusedAt("credentials.password") });

    const refused = await saveSignIn(api, "j1", CREDENTIALS);

    expect(refused?.place).toBe("password");
    expect(methods()).toEqual(["job.update"]);
  });

  it("says the sign-in is saved when only the retry failed", async () => {
    const { api } = recordingEngine({ "job.retry": new EngineError({ code: 1102, message: "the job is not failed" }) });

    const refused = await saveSignIn(api, "j1", CREDENTIALS);

    expect(refused?.place).toBeUndefined();
    expect(refused?.text).toContain("saved the sign-in but couldn't retry");
  });
});
