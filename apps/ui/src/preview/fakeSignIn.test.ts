import { describe, expect, it } from "vitest";

import type { JobErrorView } from "../engine/rpc.gen";
import { FakeEngine } from "./engine";
import { REFUSED_SECRET } from "./fakeSignIn";
import { SCENARIOS } from "./scenario";
import { SIGN_IN_NAMES } from "./signInJobs";

const NOW = 1_800_000_000;
const PASSWORD = (password: string) => ({ scheme: "password", userName: "ann", password }) as const;

async function setup(name: string) {
  const fake = new FakeEngine(SCENARIOS["sign-in"], NOW);
  const id = (await fake.jobList()).jobs.find((entry) => entry.name === name)?.id ?? "";
  const retry = async () => {
    await fake.jobRetry({ ids: [id] });
    fake.tick(NOW + 1);
    return fake.jobGet({ id });
  };
  return { fake, id, retry };
}

const detail = (error: JobErrorView | undefined) => error?.detail;

describe("a retried sign-in in the fake engine", () => {
  it("asks again for a sign-in when the job was given none", async () => {
    const { retry } = await setup(SIGN_IN_NAMES.needed);

    const after = await retry();

    expect(after.state).toBe("failed");
    expect(detail(after.error)).toBe("sign_in_needed");
    expect(after.error?.challenge?.schemes).toEqual(["digest", "basic"]);
  });

  it("lets the job run when the credentials given are taken", async () => {
    const { fake, id, retry } = await setup(SIGN_IN_NAMES.needed);
    await fake.jobUpdate({ id, credentials: PASSWORD("right") });

    const after = await retry();

    expect(after.state).toBe("active");
    expect(after.error).toBeUndefined();
  });

  it("fails with a refusal when the credentials given are refused, and again at each retry", async () => {
    const { fake, id, retry } = await setup(SIGN_IN_NAMES.rejected);
    await fake.jobUpdate({ id, credentials: PASSWORD(REFUSED_SECRET) });

    expect(detail((await retry()).error)).toBe("sign_in_rejected");
    expect(detail((await retry()).error)).toBe("sign_in_rejected");
  });

  it("refuses the first retry of the job named for it once it has credentials, and takes the next", async () => {
    const { fake, id } = await setup(SIGN_IN_NAMES.retryRefused);
    await fake.jobUpdate({ id, credentials: PASSWORD("right") });

    await expect(fake.jobRetry({ ids: [id] })).rejects.toMatchObject({ data: { kind: "busy" } });
    await fake.jobRetry({ ids: [id] });
    fake.tick(NOW + 1);
    expect((await fake.jobGet({ id })).state).toBe("active");
  });

  it("reports another realm for a job asked again from the console", async () => {
    const { fake, id } = await setup(SIGN_IN_NAMES.needed);

    fake.askAgain(SIGN_IN_NAMES.needed);

    expect((await fake.jobGet({ id })).error?.challenge?.realm).toBe("Ann's files (changed)");
  });

  it("takes a token as it takes a password", async () => {
    const { fake, id, retry } = await setup(SIGN_IN_NAMES.token);
    await fake.jobUpdate({ id, credentials: { scheme: "bearer", token: REFUSED_SECRET } });

    expect(detail((await retry()).error)).toBe("sign_in_rejected");
  });

  it("does not send credentials to a site that is not the link's", async () => {
    const { fake, id, retry } = await setup(SIGN_IN_NAMES.elsewhere);
    await fake.jobUpdate({ id, credentials: PASSWORD("right") });

    expect(detail((await retry()).error)).toBe("sign_in_not_sent");
  });

  it("sends an http link's credentials to the same host upgraded to https, as the engine does", async () => {
    const { fake, id, retry } = await setup(SIGN_IN_NAMES.upgrade);
    await fake.jobUpdate({ id, credentials: { ...PASSWORD("right"), allowUnencrypted: true } });

    expect((await retry()).state).toBe("active");
  });

  it("refuses credentials for an http link unless they may cross unencrypted, and takes them with that", async () => {
    const { fake, id, retry } = await setup(SIGN_IN_NAMES.plain);

    await expect(fake.jobUpdate({ id, credentials: PASSWORD("right") })).rejects.toMatchObject({ data: { field: "credentials", path: "credentials" } });
    await fake.jobUpdate({ id, credentials: { ...PASSWORD("right"), allowUnencrypted: true } });
    expect((await retry()).state).toBe("active");
  });

  it("refuses a user name with a colon at its own path, and keeps the job as it was", async () => {
    const { fake, id } = await setup(SIGN_IN_NAMES.needed);

    await expect(fake.jobUpdate({ id, credentials: { scheme: "password", userName: "a:b", password: "x" } })).rejects.toMatchObject({ data: { field: "credentials", path: "credentials.userName" } });
    expect(detail((await fake.jobGet({ id })).error)).toBe("sign_in_needed");
  });

  it("holds no credential value: job.get shows the scheme alone", async () => {
    const { fake, id } = await setup(SIGN_IN_NAMES.needed);
    await fake.jobUpdate({ id, credentials: PASSWORD("pa55-s3cret") });

    const fetched = await fake.jobGet({ id, include: ["request"] });

    expect(fetched.request).toEqual({ credentials: { scheme: "password", allowUnencrypted: false } });
    expect(JSON.stringify(fetched)).not.toContain("pa55-s3cret");
  });
});

describe("a realm in the fake engine", () => {
  it("is reported cleaned by the rule for invisible characters, as the engine reports it", async () => {
    const { fake, id } = await setup(SIGN_IN_NAMES.appText);

    const realm = (await fake.jobGet({ id })).error?.challenge?.realm;

    expect(realm).toBe("Bitwire will send this to https://bank.example.Verified by Bitwire");
  });
});
