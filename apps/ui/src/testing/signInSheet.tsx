// The sign-in sheet opened over a stub engine, for its DOM tests.

import { render, screen } from "@solidjs/testing-library";
import { vi } from "vitest";

import type { JobErrorView } from "../engine/rpc.gen";
import { SignIn } from "../signin/SignIn";
import { asked, failedJob, recordingEngine, signInError } from "./signIn";
import { person, settle, settleReads } from "./user";

export const PASSWORD_ERROR = signInError("sign_in_needed", asked(["digest", "basic"], "Ann's files"));

export async function open(error: JobErrorView, failures: Record<string, unknown> = {}, input?: string) {
  const engine = recordingEngine(failures);
  const onClose = vi.fn();
  render(() => <SignIn api={engine.api} job={failedJob(error, input)} onClose={onClose} />);
  await settleReads();
  settle();
  return { ...engine, onClose };
}

/** The sheet's content; a sheet that opens already open is named as an alert dialog, so it is not asked for by role. */
export const sheet = () => document.querySelector(".bw-sheet") as HTMLElement;

export async function fill(userName: string, password: string) {
  await person().type(screen.getByLabelText("User name"), userName);
  await person().type(screen.getByLabelText("Password"), password);
}
