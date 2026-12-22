// A stub engine and failed jobs for the sign-in DOM tests.

import { type AuthChallenge, type AuthScheme, EngineApi, type JobErrorView, type JobView } from "../engine/rpc.gen";
import type { Row } from "../jobs/table";
import { refused } from "../preview/refusals";
import { job } from "../sidebar/fixtures";

export interface Call {
  method: string;
  params: unknown;
}

/** An engine that records its calls and refuses the methods in `failures`. */
export function recordingEngine(failures: Record<string, unknown> = {}) {
  const calls: Call[] = [];
  const api = new EngineApi({
    call: (method, params) => {
      calls.push({ method, params });
      return method in failures ? Promise.reject(failures[method]) : Promise.resolve({ jobs: [] });
    },
  });
  return { api, calls, methods: () => calls.map((call) => call.method) };
}

/** `job.update` refused at `path` of the credentials. */
export const refusedAt = (path: string) => refused({ kind: "invalid_input", field: "credentials", path }, "the engine's own words");

/** The challenge of a server at `origin` that offers `schemes`. */
export function asked(schemes: AuthScheme[], realm?: string, origin = "https://files.example.com"): AuthChallenge {
  return { origin, schemes, ...(realm === undefined ? {} : { realm }) };
}

export function signInError(detail: JobErrorView["detail"], challenge: AuthChallenge = asked(["basic"])): JobErrorView {
  return { kind: "auth_required", message: "an engine message", ...(detail === undefined ? {} : { detail }), challenge };
}

export function failedJob(error: JobErrorView, input = "https://files.example.com/a.iso"): JobView {
  return { ...job("j1", { state: "failed" }), input, error };
}

export const rowOf = (entry: JobView): Row => ({ job: entry, speed: 0, connections: 0, revision: 0 });
