// A folder the engine refuses in the edit sheet (FEATURES §5 "Job editor",
// P-102): its words come from the refusal's rule, under the Folder field.

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { EVERYTHING_SAVED } from "../preview/requestJobs";
import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { EditSheet } from "./EditSheet";

describe("a folder the engine refuses as a job's new folder", () => {
  it("says to choose a folder Bitwire can save to, under the Folder field", async () => {
    const user = person();
    const { api } = await fakeApi("request-options");
    const job = (await api.jobList()).jobs.find((entry) => entry.name === EVERYTHING_SAVED) as JobView;
    render(() => <EditSheet api={api} jobs={[job]} queues={new Map()} sizeBase={1000} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);
    await settleReads();

    const folder = screen.getByLabelText("Folder");
    await user.clear(folder);
    await user.type(folder, "/Volumes/read-only");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await settleReads();

    const words = screen.getByText("Choose a folder that exists and that Bitwire can save to.");
    expect(folder.getAttribute("aria-describedby")?.split(" ")).toContain(words.id);
    expect(screen.queryByText(/can't write to this folder/)).toBeNull();
  });
});
