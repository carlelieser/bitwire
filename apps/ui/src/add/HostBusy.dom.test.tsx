import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import { fakeApi, type Intercept } from "../request/fakeApi";
import { isUnavailable, person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const BUSY = "https://files.example/host-busy.iso";
const ALL_BUSY = "https://files.example/all-busy.iso";
const QUIET = "https://files.example/host-quiet.iso";
/** 2027-01-15 10:00:00 UTC. */
const NOW_MS = Date.UTC(2027, 0, 15, 10, 0, 0);
/** The engine's wait for a connection, independent of the fake's own constant. */
const ENGINE_WAIT_MS = 5000;

async function open(link: string, intercept?: Intercept) {
  vi.setSystemTime(NOW_MS);
  const { api, calls, transport } = await fakeApi("request-options", intercept);
  render(() => (
    <AddDialog api={api} transport={transport} isStandalone={false} initial={link} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />
  ));
  await settleReads();
  return { user: person(), calls };
}

async function answered(link: string, intercept?: Intercept) {
  const opened = await open(link, intercept);
  await vi.advanceTimersByTimeAsync(ENGINE_WAIT_MS);
  return opened;
}

const row = () => screen.getAllByRole("listitem")[0] as HTMLElement;
const checkbox = () => within(row()).getByRole("checkbox") as HTMLInputElement;
const download = () => screen.getByRole("button", { name: "Download" }) as HTMLButtonElement;
const probes = (calls: [string, unknown][]) => calls.filter(([method]) => method === "job.probe");
/** The status's tone, by its class: `info`, or `failed` for an error. */
const toneOf = (title: string) => within(row()).getByText(title).className;

async function retry(user: ReturnType<typeof person>) {
  await user.click(within(row()).getByRole("button", { name: "Retry" }));
  await vi.advanceTimersByTimeAsync(ENGINE_WAIT_MS);
}

describe("a link whose host is busy", () => {
  it("reads Checking… while the engine waits for a connection", async () => {
    await open(BUSY);

    expect(within(row()).getByText("Checking…")).toBeTruthy();
    await vi.advanceTimersByTimeAsync(ENGINE_WAIT_MS);
    expect(within(row()).queryByText("Checking…")).toBeNull();
  });

  it("says other downloads use the server's connections, as info, stays checked, and can be added", async () => {
    await answered(BUSY);

    expect(within(row()).getByText("Connections in use")).toBeTruthy();
    expect(within(row()).getByText("Other downloads use Bitwire's connections to this server; details come when it starts")).toBeTruthy();
    expect(toneOf("Connections in use")).toBe("info");
    expect(checkbox().checked).toBe(true);
    expect(isUnavailable(download())).toBe(false);
  });

  it("says all of Bitwire's connections are in use under the global limit, naming no server", async () => {
    await answered(ALL_BUSY);

    expect(within(row()).getByText("Other downloads use all of Bitwire's connections; details come when it starts")).toBeTruthy();
    expect(within(row()).queryByText(/server/)).toBeNull();
    expect(toneOf("Connections in use")).toBe("info");
    expect(checkbox().checked).toBe(true);
  });

  it("says until when the server asked to wait, as info, and stays checked", async () => {
    await answered(QUIET);

    expect(within(row()).getByText("Server asked to wait")).toBeTruthy();
    const until = new Date(NOW_MS + 30_000).toLocaleTimeString("en-GB", { hourCycle: "h23" });
    expect(within(row()).getByText(`Until ${until}; the download starts then`)).toBeTruthy();
    expect(toneOf("Server asked to wait")).toBe("info");
    expect(checkbox().checked).toBe(true);
    expect(isUnavailable(download())).toBe(false);
  });

  it("probes again on the row's Retry", async () => {
    const { user, calls } = await answered(BUSY);

    await retry(user);

    expect(probes(calls)).toHaveLength(2);
    expect(within(row()).getByText("Connections in use")).toBeTruthy();
  });

  it("keeps focus in the row, on its checkbox, as Retry gives way to Checking…", async () => {
    const { user } = await answered(BUSY);
    within(row()).getByRole("button", { name: "Retry" }).focus();

    await user.keyboard("{Enter}");

    expect(within(row()).getByText("Checking…")).toBeTruthy();
    expect(document.activeElement).toBe(checkbox());
  });
});

describe("a failed row whose Retry finds the host busy", () => {
  const failsFirst = (): Intercept => {
    let isFirst = true;
    return (method) => {
      if (method !== "job.probe" || !isFirst) {
        return undefined;
      }
      isFirst = false;
      return new EngineError({ code: 1104, message: "connection reset", data: { kind: "invalid_input", error: { kind: "network" } } as never });
    };
  };

  it("is checked again and no longer shows its failure", async () => {
    const { user } = await answered(BUSY, failsFirst());
    expect(checkbox().checked).toBe(false);

    await retry(user);

    expect(within(row()).queryByText("Failed")).toBeNull();
    expect(within(row()).getByText("Connections in use")).toBeTruthy();
    expect(checkbox().checked).toBe(true);
  });

  it("stays unchecked when the person unchecked it", async () => {
    const { user } = await answered(BUSY);
    await user.click(checkbox());

    await retry(user);

    expect(within(row()).getByText("Connections in use")).toBeTruthy();
    expect(checkbox().checked).toBe(false);
  });
});
