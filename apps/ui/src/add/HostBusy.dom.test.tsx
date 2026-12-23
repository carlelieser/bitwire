import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const BUSY = "https://files.example/host-busy.iso";
const QUIET = "https://files.example/host-quiet.iso";

async function open(link: string) {
  const { api, calls, transport } = await fakeApi("request-options");
  render(() => (
    <AddDialog api={api} transport={transport} isStandalone={false} initial={link} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />
  ));
  await settleReads();
  return { user: person(), calls };
}

const row = () => screen.getAllByRole("listitem")[0] as HTMLElement;
const download = () => screen.getByRole("button", { name: "Download" }) as HTMLButtonElement;
const probes = (calls: [string, unknown][]) => calls.filter(([method]) => method === "job.probe");

describe("a link whose host is busy", () => {
  it("says other downloads use the connections, stays checked, and can be added", async () => {
    await open(BUSY);

    expect(within(row()).getByText("Connections in use")).toBeTruthy();
    expect(within(row()).getByText("By other downloads; details come when it starts")).toBeTruthy();
    expect(within(row()).queryByText("The server asked to wait")).toBeNull();
    expect((within(row()).getByRole("checkbox") as HTMLInputElement).checked).toBe(true);
    expect(download().disabled).toBe(false);
  });

  it("says the server asked to wait when the host is quiet", async () => {
    await open(QUIET);

    expect(within(row()).getByText("Host busy")).toBeTruthy();
    expect(within(row()).getByText("The server asked to wait")).toBeTruthy();
  });

  it("probes again on the row's Retry", async () => {
    const { user, calls } = await open(BUSY);

    await user.click(within(row()).getByRole("button", { name: "Retry" }));
    await settleReads();

    expect(probes(calls)).toHaveLength(2);
    expect(within(row()).getByText("Connections in use")).toBeTruthy();
  });
});
