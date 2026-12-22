import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createSignal, Show } from "solid-js";
import { describe, expect, it } from "vitest";

import { failedJob, recordingEngine } from "../testing/signIn";
import { fill, open, PASSWORD_ERROR } from "../testing/signInSheet";
import { person, settle, settleReads } from "../testing/user";
import { SignIn } from "./SignIn";

describe("the Sign in sheet's keyboard", () => {
  it("starts in the first field, saves on Enter, and not on the Enter that ends a composition", async () => {
    const { methods } = await open(PASSWORD_ERROR);
    const user = screen.getByLabelText("User name");
    await fill("ann", "pw");

    fireEvent.keyDown(user, { key: "Enter", isComposing: true });
    fireEvent.keyDown(user, { key: "Enter", keyCode: 229 });
    await settleReads();
    expect(methods()).toEqual([]);

    await person().keyboard("{Enter}");
    await settleReads();
    expect(methods()).toEqual(["job.update", "job.retry"]);
  });

  it("focuses the user name on opening", async () => {
    await open(PASSWORD_ERROR);

    expect(document.activeElement).toBe(screen.getByLabelText("User name"));
  });

  it("closes on Escape without sending anything", async () => {
    const { methods, onClose } = await open(PASSWORD_ERROR);
    await fill("ann", "pw");

    await person().keyboard("{Escape}");

    expect(onClose).toHaveBeenCalledOnce();
    expect(methods()).toEqual([]);
  });
});

describe("where the focus goes", () => {
  function Pane() {
    const [isOpen, setOpen] = createSignal(false);
    const engine = recordingEngine();
    return (
      <aside class="detail-pane" tabIndex={-1} aria-label="Pane">
        <button type="button" onClick={() => setOpen(true)}>
          Open
        </button>
        <Show when={isOpen()}>
          <SignIn api={engine.api} job={failedJob(PASSWORD_ERROR)} onClose={() => setOpen(false)} />
        </Show>
      </aside>
    );
  }

  it("returns to the action that opened the sheet when it is closed unsaved", async () => {
    render(() => <Pane />);
    const opener = screen.getByRole("button", { name: "Open" });
    await person().click(opener);
    await settleReads();
    settle();

    await person().keyboard("{Escape}");
    await settleReads();
    settle();

    expect(document.activeElement).toBe(opener);
  });

  it("goes to the pane around the action when the sign-in is saved, as the action goes with the failure", async () => {
    render(() => <Pane />);
    await person().click(screen.getByRole("button", { name: "Open" }));
    await settleReads();
    settle();
    await fill("ann", "pw");

    await person().keyboard("{Enter}");
    await settleReads();
    settle();

    expect(document.activeElement).toBe(screen.getByLabelText("Pane"));
  });
});

