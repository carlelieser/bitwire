import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { recordingEngine, rowOf } from "../testing/signIn";
import { person } from "../testing/user";
import { fileReplaced, replaces } from "./model";
import { Overview } from "./Overview";

function show(entry: JobView) {
  const onCommand = vi.fn();
  render(() => <Overview api={recordingEngine().api} row={rowOf(entry)} detail={undefined} queueName={undefined} onReveal={() => undefined} sizeBase={1000} isDisabled={false} onCommand={onCommand} />);
  return onCommand;
}

const stopped = (detail?: "conflict_skip" | "conflict_fail" | "folder_in_the_way") =>
  ({ ...job("j1", { state: "failed" }), error: { kind: "file_exists", message: "an engine message", ...(detail === undefined ? {} : { detail }) } }) as JobView;

describe("a download a name clash stopped", () => {
  it("says why in the window's words and retries by pointer", async () => {
    const onCommand = show(stopped("conflict_skip"));

    expect(screen.getByRole("alert").textContent).toContain("so the download was skipped");
    expect(screen.queryByText("an engine message")).toBeNull();
    await person().click(screen.getByRole("button", { name: "Retry" }));

    expect(onCommand).toHaveBeenCalledWith("retry");
  });

  it("retries by keyboard", async () => {
    const onCommand = show(stopped("conflict_fail"));

    screen.getByRole("button", { name: "Retry" }).focus();
    await person().keyboard("{Enter}");

    expect(screen.getByRole("alert").textContent).toContain("so the download stopped");
    expect(onCommand).toHaveBeenCalledWith("retry");
  });

  it("says a folder has the name, whatever the engine's message", () => {
    show(stopped("folder_in_the_way"));

    expect(screen.getByRole("alert").textContent).toContain("A folder in the download's folder has this name");
  });
});

describe("a finished download whose file another download replaced", () => {
  it("says so, as a warning, and a finished one that still owns its file says nothing", () => {
    show({ ...job("j2", { state: "complete" }), fileReplaced: true });

    expect(screen.getByRole("status").textContent).toBe(fileReplaced());
  });

  it("says nothing of it when the file is its own", () => {
    show(job("j3", { state: "complete" }));

    expect(screen.queryByText(fileReplaced())).toBeNull();
  });
});

describe("a download added with Overwrite", () => {
  const added = (state: JobView["state"], conflict: JobView["conflict"]) => ({ ...job("j4", { state }), conflict }) as JobView;

  it("says it replaces a file of its name while it is queued, running or paused", () => {
    for (const state of ["queued", "active", "paused"] as const) {
      const { unmount } = render(() => <Overview api={recordingEngine().api} row={rowOf(added(state, "overwrite"))} detail={undefined} queueName={undefined} onReveal={() => undefined} sizeBase={1000} isDisabled={false} onCommand={vi.fn()} />);
      expect(screen.getByRole("status").textContent).toBe(replaces());
      unmount();
    }
  });

  it("says nothing of it for another policy, or once the download is done", () => {
    show(added("active", "rename"));
    expect(screen.queryByText(replaces())).toBeNull();
    show(added("complete", "overwrite"));
    expect(screen.queryByText(replaces())).toBeNull();
  });
});
