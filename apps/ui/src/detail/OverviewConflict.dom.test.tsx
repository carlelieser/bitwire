import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { recordingEngine, rowOf } from "../testing/signIn";
import { person } from "../testing/user";
import { FILE_REPLACED } from "./model";
import { Overview } from "./Overview";

function show(entry: JobView) {
  const onCommand = vi.fn();
  render(() => <Overview api={recordingEngine().api} row={rowOf(entry)} detail={undefined} queueName={undefined} sizeBase={1000} isDisabled={false} onCommand={onCommand} />);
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

    expect(screen.getByRole("status").textContent).toBe(FILE_REPLACED);
  });

  it("says nothing of it when the file is its own", () => {
    show(job("j3", { state: "complete" }));

    expect(screen.queryByText(FILE_REPLACED)).toBeNull();
  });
});
