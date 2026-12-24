import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";
import { reportAdded } from "./standalone";

const KNOWN = "https://files.example/known.iso";
const NEW = "https://files.example/new.iso";

async function open(text: string) {
  const { api, transport } = await fakeApi("request-options");
  await api.jobAdd({ inputs: [KNOWN] });
  // The link became a job after the dialog looked: the check says fresh, and the add skips it.
  api.jobCheckDuplicates = async ({ inputs }) => ({ duplicates: inputs.map(() => ({ kind: "fresh" as const })) });
  const shell = { closeAddWindow: vi.fn(async () => undefined), notifyAdded: vi.fn() };
  render(() => (
    <AddDialog
      api={api}
      transport={transport}
      isStandalone
      initial={text}
     
      sizeBase={1000}
      isMac={false}
      onClose={() => void shell.closeAddWindow()}
      onAdded={({ jobs }, notice) => reportAdded(shell, jobs, notice)}
      chooseFolder={async () => null}
    />
  ));
  await settleReads();
  return { shell, user: person() };
}

async function addWithAgent(user: ReturnType<typeof person>) {
  const toggle = screen.getByRole("button", { name: /Advanced/ });
  if (toggle.getAttribute("aria-expanded") !== "true") {
    await user.click(toggle);
  }
  await user.type(screen.getByLabelText("User agent"), "Agent/1");
  await user.click(screen.getByRole("button", { name: "Download" }));
  await settleReads();
}

describe("the standalone add window", () => {
  it("closes and hands the main window's notice of a skipped duplicate's options to the notification", async () => {
    const { shell, user } = await open(KNOWN);

    await addWithAgent(user);

    expect(shell.notifyAdded).toHaveBeenCalledWith([], "Options not applied to known.iso: already in downloads.");
    expect(shell.closeAddWindow).toHaveBeenCalledTimes(1);
  });

  it("adds a new link with no notice", async () => {
    const { shell, user } = await open(NEW);

    await addWithAgent(user);

    expect(shell.notifyAdded).toHaveBeenCalledTimes(1);
    const [jobs, notice] = shell.notifyAdded.mock.calls[0] ?? [];
    expect([jobs.map((job: { name: string }) => job.name), notice]).toEqual([["new.iso"], undefined]);
  });
});
