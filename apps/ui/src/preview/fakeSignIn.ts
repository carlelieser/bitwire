// What a retry comes to for a job that failed asking for a sign-in: the fake
// holds a verdict on the credentials the job was given, never the credentials.
// A password or token of `wrong` is refused by the server; any other is taken.

import type { CredentialsParams, JobErrorView, JobView } from "../engine/rpc.gen";
import { originOf } from "../request/signIn";
import { maySendTo } from "../signin/origins";
import { refused } from "./refusals";

/** The credentials the fake server refuses. */
export const REFUSED_SECRET = "wrong";

/** A job with this in its name refuses its first retry once it has credentials, as a busy engine might. */
export const REFUSES_RETRY = "retry-refused-once";

type Verdict = "accepted" | "refused";

function verdictOf(credentials: CredentialsParams): Verdict {
  const secret = credentials.scheme === "bearer" ? credentials.token : credentials.password;
  return secret === REFUSED_SECRET ? "refused" : "accepted";
}

export class FakeSignIns {
  private readonly verdicts = new Map<string, Verdict>();
  /** What a started retry fails with, until its job runs. */
  private readonly failures = new Map<string, JobErrorView>();
  private readonly refusedRetries = new Set<string>();

  /** Refuses the retry of `entries` when one of them is a first retry to refuse. */
  checkRetry(entries: readonly JobView[]): void {
    const first = entries.find((entry) => entry.name.includes(REFUSES_RETRY) && this.verdicts.has(entry.id) && !this.refusedRetries.has(entry.id));
    if (first !== undefined) {
      this.refusedRetries.add(first.id);
      throw refused({ kind: "busy" }, "the engine is busy writing its database");
    }
  }

  /** `job.update`'s credentials: kept as a verdict, or removed with `null`. */
  keep(id: string, credentials: CredentialsParams | null | undefined): void {
    if (credentials === null) {
      this.verdicts.delete(id);
    } else if (credentials !== undefined) {
      this.verdicts.set(id, verdictOf(credentials));
    }
  }

  /** A retry of a job that failed with `error`: how the server answers this time, or none when it lets the job run. */
  attempt(id: string, error: JobErrorView, link: string): void {
    const challenge = error.challenge;
    const answered = (detail: "sign_in_needed" | "sign_in_not_sent" | "sign_in_rejected"): JobErrorView => ({
      kind: "auth_required",
      detail,
      message: `${challenge?.origin ?? originOf(link)} asked for a sign-in`,
      ...(challenge === undefined ? {} : { challenge }),
    });
    const verdict = this.verdicts.get(id);
    if (verdict === undefined) {
      this.failures.set(id, answered("sign_in_needed"));
    } else if (challenge !== undefined && !maySendTo(link, challenge.origin)) {
      this.failures.set(id, answered("sign_in_not_sent"));
    } else if (verdict === "refused") {
      this.failures.set(id, answered("sign_in_rejected"));
    }
  }

  /** The failures retries end in, once each: the jobs the server lets in have none. */
  takeFailures(): [string, JobErrorView][] {
    const taken = [...this.failures];
    this.failures.clear();
    return taken;
  }
}
