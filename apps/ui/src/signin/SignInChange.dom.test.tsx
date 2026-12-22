import { render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { JobErrorView } from "../engine/rpc.gen";
import { asked, failedJob, recordingEngine, signInError } from "../testing/signIn";
import { fill, PASSWORD_ERROR } from "../testing/signInSheet";
import { settle, settleReads } from "../testing/user";
import { SignIn } from "./SignIn";

const CHANGED = "The site's request for a sign-in changed, so Bitwire cleared the password and token. Check who receives it, then type them again.";

async function openOver(error: JobErrorView) {
  const [entry, setEntry] = createSignal(failedJob(error, "http://files.example.com/a.iso"));
  render(() => <SignIn api={recordingEngine().api} job={entry()} onClose={() => undefined} />);
  await settleReads();
  settle();
  return (next: JobErrorView) => setEntry({ ...entry(), error: next });
}

const valueOf = (label: string) => (screen.getByLabelText(label) as HTMLInputElement).value;

describe("a sign-in request that changes while the sheet is open", () => {
  it("clears the typed password and says the request changed when the job fails asking another way", async () => {
    const failAgain = await openOver(signInError("sign_in_needed", asked(["basic"], "Ann's files", "http://files.example.com")));
    await fill("ann", "s3cret");

    failAgain(signInError("sign_in_needed", asked(["basic"], "Bank login", "https://files.example.com")));
    await settleReads();

    expect(valueOf("Password")).toBe("");
    expect(valueOf("User name")).toBe("ann");
    expect(screen.getByText(CHANGED)).toBeTruthy();
    expect(document.querySelector(".bw-sheet")?.textContent).toContain("https://files.example.com asked for it");
  });

  it("keeps what was typed when the same request is reported again", async () => {
    const failAgain = await openOver(PASSWORD_ERROR);
    await fill("ann", "s3cret");

    failAgain({ ...PASSWORD_ERROR, message: "reported again" });
    await settleReads();

    expect(valueOf("Password")).toBe("s3cret");
    expect(screen.queryByText(CHANGED)).toBeNull();
  });
});
