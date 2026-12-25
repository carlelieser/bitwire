// An add the engine refuses because its folder lies inside a torrent's folder
// (FEATURES §5 "Add dialog", P-36), through the real add flow: the refusal
// reaches the form wrapped in an `AddFailure`, and still shows its words.

import { cleanup, render, screen } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

afterEach(cleanup);

const TORRENT = "01BX5ZZKBKACTAV9WEVGEMMVR1";

const claim = () => new EngineError({ code: 1104, message: "inside", data: { kind: "invalid_input", field: "directory", path: "options.directory", jobId: TORRENT } });

describe("an add into a torrent's folder", () => {
  it("says so under the Folder field and raises no alert of the dialog's", async () => {
    const { api, transport } = await fakeApi("empty", (method) => (method === "job.add" ? claim() : undefined));
    render(() => <AddDialog api={api} transport={transport} initial="https://files.example/a.bin" sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />);
    await settleReads();

    await person().click(screen.getByRole("button", { name: "Download" }));
    await settleReads();

    expect(document.getElementById("add-folder-message")?.textContent).toBe("This folder is inside the folder of another download, which holds that download's files. Choose another folder.");
    expect(document.querySelector(".add-form > .bw-inline-alert")).toBeNull();
  });
});
