import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { EngineApi, type JobView, type RequestView } from "../engine/rpc.gen";
import { refused } from "../preview/refusals";
import { KEYCHAIN_RETRIES, watchRequest } from "./requestFeed";
import { RETRY_FIRST_MS, RETRY_LAST_MS } from "./retry";

const ANSWER: RequestView = { headerNames: ["Authorization"], cookies: { count: 1, names: ["session"] } };

/** An engine answering `job.get` with what `reply` makes of each call. */
function engine(reply: (call: number) => Partial<JobView>) {
  const calls: unknown[] = [];
  const api = new EngineApi({
    call: (method, params) => {
      calls.push([method, params]);
      try {
        return Promise.resolve(reply(calls.length));
      } catch (error) {
        return Promise.reject(error);
      }
    },
  });
  return { api, calls };
}

const listener = () => ({ onRequest: vi.fn(), onFailure: vi.fn() });
const failing = (times: number, then: Partial<JobView>) => (call: number) => {
  if (call <= times) {
    throw new Error("keychain locked");
  }
  return then;
};

const keychain = (detail: "credentials_unavailable" | "credentials_unreadable") => () => {
  throw refused({ kind: "storage", error: { kind: "storage", detail } }, "the credential store could not be reached");
};

/** An engine failing each call as `sequence` says: a locked keychain or a plain failure. */
const sequenced = (sequence: ("locked" | "plain")[]) => (call: number) => {
  if (sequence[call - 1] === "plain") {
    throw new Error("keychain locked");
  }
  return keychain("credentials_unavailable")();
};

describe("watchRequest", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("reads the options once and never again", async () => {
    const fake = engine(() => ({ request: ANSWER }));
    const heard = listener();
    watchRequest(fake.api, "j1", heard);

    await vi.advanceTimersByTimeAsync(RETRY_LAST_MS * 2);

    expect(fake.calls).toEqual([["job.get", { id: "j1", include: ["request"] }]]);
    expect(heard.onRequest).toHaveBeenCalledExactlyOnceWith(ANSWER);
    expect(heard.onFailure).not.toHaveBeenCalled();
  });

  it("reports a job with no options as having none", async () => {
    const heard = listener();
    watchRequest(engine(() => ({})).api, "j1", heard);

    await vi.advanceTimersByTimeAsync(0);

    expect(heard.onRequest).toHaveBeenCalledExactlyOnceWith({});
  });

  it("tries a failed read again after 1 s, then 2 s, doubling up to 30 s", async () => {
    const fake = engine(failing(8, { request: ANSWER }));
    const heard = listener();
    watchRequest(fake.api, "j1", heard);
    await vi.advanceTimersByTimeAsync(0);

    for (const [index, delay] of [RETRY_FIRST_MS, 2_000, 4_000, 8_000, 16_000, RETRY_LAST_MS, RETRY_LAST_MS].entries()) {
      await vi.advanceTimersByTimeAsync(delay - 1);
      expect(fake.calls).toHaveLength(index + 1);
      await vi.advanceTimersByTimeAsync(1);
      expect(fake.calls).toHaveLength(index + 2);
    }
    expect(heard.onFailure).toHaveBeenCalledTimes(8);
    expect(heard.onRequest).not.toHaveBeenCalled();
  });

  it("stops trying once a read answers", async () => {
    const fake = engine(failing(1, { request: ANSWER }));
    const heard = listener();
    watchRequest(fake.api, "j1", heard);
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS);

    await vi.advanceTimersByTimeAsync(RETRY_LAST_MS * 2);

    expect(fake.calls).toHaveLength(2);
    expect(heard.onRequest).toHaveBeenCalledExactlyOnceWith(ANSWER);
  });

  it("reports nothing and tries nothing after it is stopped", async () => {
    const fake = engine(failing(2, { request: ANSWER }));
    const heard = listener();
    const stop = watchRequest(fake.api, "j1", heard);
    await vi.advanceTimersByTimeAsync(0);
    stop();

    await vi.advanceTimersByTimeAsync(RETRY_LAST_MS * 2);

    expect(fake.calls).toHaveLength(1);
    expect(heard.onFailure).toHaveBeenCalledTimes(1);
  });

  it("reports a read that was in flight when it stopped as nothing", async () => {
    const fake = engine(() => ({ request: ANSWER }));
    const heard = listener();
    watchRequest(fake.api, "j1", heard)();

    await vi.advanceTimersByTimeAsync(0);

    expect(heard.onRequest).not.toHaveBeenCalled();
  });

  it("never tries a key that cannot be read again on its own", async () => {
    const fake = engine(keychain("credentials_unreadable"));
    const heard = listener();
    watchRequest(fake.api, "j1", heard);

    await vi.advanceTimersByTimeAsync(RETRY_LAST_MS * 4);

    expect(fake.calls).toHaveLength(1);
    expect(heard.onFailure).toHaveBeenCalledTimes(1);
  });

  it("tries a locked keychain again three times on the delays, then waits", async () => {
    const fake = engine(keychain("credentials_unavailable"));
    const heard = listener();
    watchRequest(fake.api, "j1", heard);

    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS + 2_000 + 4_000);
    expect(fake.calls).toHaveLength(KEYCHAIN_RETRIES + 1);
    await vi.advanceTimersByTimeAsync(RETRY_LAST_MS * 4);

    expect(fake.calls).toHaveLength(KEYCHAIN_RETRIES + 1);
    expect(heard.onFailure).toHaveBeenCalledTimes(KEYCHAIN_RETRIES + 1);
  });

  it("keeps trying any other failure while it fails", async () => {
    const fake = engine(failing(20, { request: ANSWER }));
    watchRequest(fake.api, "j1", listener());

    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS + 2_000 + 4_000 + 8_000 + 16_000 + RETRY_LAST_MS * 3);

    expect(fake.calls.length).toBeGreaterThan(KEYCHAIN_RETRIES + 2);
  });

  it("tries a locked keychain three times on 1, 2, and 4 s after plain failures", async () => {
    const fake = engine(sequenced(["plain", "plain", ...Array<"locked">(10).fill("locked")]));
    watchRequest(fake.api, "j1", listener());
    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS + 2_000);
    expect(fake.calls).toHaveLength(3);

    for (const [index, delay] of [RETRY_FIRST_MS, 2_000, 4_000].entries()) {
      await vi.advanceTimersByTimeAsync(delay - 1);
      expect(fake.calls).toHaveLength(index + 3);
      await vi.advanceTimersByTimeAsync(1);
      expect(fake.calls).toHaveLength(index + 4);
    }
    await vi.advanceTimersByTimeAsync(RETRY_LAST_MS * 4);

    expect(fake.calls).toHaveLength(2 + KEYCHAIN_RETRIES + 1);
  });

  it("counts only locked failures in a row: a plain failure between two starts the count again", async () => {
    const fake = engine(sequenced(["locked", "plain", ...Array<"locked">(10).fill("locked")]));
    watchRequest(fake.api, "j1", listener());

    await vi.advanceTimersByTimeAsync(RETRY_FIRST_MS * 2 + 1_000 + 2_000 + 4_000);
    expect(fake.calls).toHaveLength(2 + KEYCHAIN_RETRIES + 1);
    await vi.advanceTimersByTimeAsync(RETRY_LAST_MS * 4);

    expect(fake.calls).toHaveLength(2 + KEYCHAIN_RETRIES + 1);
  });
});
