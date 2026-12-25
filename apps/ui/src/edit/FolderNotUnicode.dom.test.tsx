// The edit sheet's folder picker giving a folder whose path isn't valid
// text: said under the Folder field, the folder kept (#617, P-146).

import { render, screen } from "@solidjs/testing-library";
import { expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { EVERYTHING_SAVED } from "../preview/requestJobs";
import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { EditSheet } from "./EditSheet";

const SAID = "This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.";

it("says so under the Folder field, keeps the folder as it was, and keeps the sheet open", async () => {
  const { api } = await fakeApi("request-options");
  const job = (await api.jobList()).jobs.find((entry) => entry.name === EVERYTHING_SAVED) as JobView;
  const closed: true[] = [];
  render(() => <EditSheet api={api} jobs={[job]} queues={new Map()} sizeBase={1000} chooseFolder={async () => ({ kind: "not_unicode" })} onClose={() => closed.push(true)} />);
  await settleReads();
  const folder = screen.getByLabelText("Folder") as HTMLInputElement;
  const before = folder.value;

  await person().click(screen.getByRole("button", { name: "Choose…" }));
  await settleReads();

  expect(screen.getByText(SAID)).toBeTruthy();
  expect(folder.getAttribute("aria-invalid")).toBe("true");
  expect(folder.value).toBe(before);
  expect(closed).toEqual([]);
});
