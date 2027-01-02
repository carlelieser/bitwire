import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { fakeApi } from "../request/fakeApi";
import { isUnavailable, person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const FIRST = "https://files.example/first.iso";
const CAPPED = "https://files.example/limit-capped.iso";

async function open() {
  const { api, calls, transport } = await fakeApi("request-options");
  const added: JobView[][] = [];
  render(() => (
    <AddDialog api={api} transport={transport} isStandalone={false} initial={`${FIRST}\n${CAPPED}`} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={({ jobs }) => added.push(jobs)} chooseFolder={async () => null} />
  ));
  await settleReads();
  return { user: person(), calls, added };
}

const row = (name: "first" | "capped") => screen.getAllByRole("listitem")[name === "first" ? 0 : 1] as HTMLElement;
const amount = () => screen.getByLabelText("Speed limit, amount") as HTMLInputElement;
const toggle = () => screen.getByRole("switch", { name: "Speed limit" });
const download = () => screen.getByRole("button", { name: "Download" }) as HTMLButtonElement;

async function limitRow(user: ReturnType<typeof person>, name: "first" | "capped", megabytes: string) {
  await user.click(row(name));
  await settleReads();
  const advanced = screen.getByRole("button", { name: /Advanced/ });
  if (advanced.getAttribute("aria-expanded") !== "true") {
    await user.click(advanced);
  }
  if (toggle().getAttribute("aria-checked") !== "true") {
    await user.click(toggle());
  }
  await user.clear(amount());
  await user.type(amount(), megabytes);
}

describe("the speed limit of each row in the add dialog", () => {
  it("sends each row's own limit in bytes per second, and shows the engine's refusal under the second row only", async () => {
    const { user, calls } = await open();
    await limitRow(user, "first", "1");
    await limitRow(user, "capped", "5");

    await user.click(download());
    await settleReads();

    const sent = calls.filter(([method]) => method === "job.add").map(([, params]) => params);
    expect(sent[0]).toMatchObject({ inputs: [{ input: FIRST, options: { downloadLimit: 1_000_000 } }, { input: CAPPED, options: { downloadLimit: 5_000_000 } }] });
    expect(screen.getByText("Enter a speed from 1 KB/s to 2 MB/s.")).toBeTruthy();
    expect(amount().getAttribute("aria-invalid")).toBe("true");
    expect(isUnavailable(download())).toBe(true);
    expect(within(row("capped")).getByText("Options refused")).toBeTruthy();

    await user.click(row("first"));
    await settleReads();
    expect(screen.queryByText("Enter a speed from 1 KB/s to 2 MB/s.")).toBeNull();
    expect(amount().getAttribute("aria-invalid")).toBe("false");
  });

  it("lets the refused row go ahead once its number is edited, and adds both with their limits", async () => {
    const { user, added } = await open();
    await limitRow(user, "first", "1");
    await limitRow(user, "capped", "5");
    await user.click(download());
    await settleReads();

    await user.click(row("capped"));
    await settleReads();
    await user.clear(amount());
    await user.type(amount(), "2");
    await vi.advanceTimersByTimeAsync(300);
    expect(isUnavailable(download())).toBe(false);
    await user.click(download());
    await settleReads();

    expect(added.at(-1)?.map((job) => job.downloadLimit)).toEqual([1_000_000, 2_000_000]);
  });

  it("sends no limit for a row switched off again, and blocks Download while a number is not a speed", async () => {
    const { user, calls } = await open();
    await limitRow(user, "first", "1");
    await user.click(toggle());
    expect(screen.getByText("No limit of its own")).toBeTruthy();

    await limitRow(user, "capped", "fast");
    expect(screen.getByText("Enter a speed such as 5 or 500k.")).toBeTruthy();
    expect(isUnavailable(download())).toBe(true);

    await user.clear(amount());
    await user.type(amount(), "1");
    expect(isUnavailable(download())).toBe(false);
    await user.click(download());
    await settleReads();

    const sent = calls.find(([method]) => method === "job.add")?.[1] as { inputs: unknown[] };
    expect(sent.inputs).toEqual([{ input: FIRST, key: expect.any(String) }, { input: CAPPED, key: expect.any(String), options: { downloadLimit: 1_000_000 } }]);
  });

  it("does not add on the Enter that ends an input method's composition in the number, and adds on the next Enter", async () => {
    const { user, calls } = await open();
    await limitRow(user, "first", "2");

    fireEvent.keyDown(amount(), { key: "Enter", isComposing: true });
    fireEvent.keyDown(amount(), { key: "Enter", keyCode: 229 });
    await settleReads();
    expect(calls.filter(([method]) => method === "job.add")).toEqual([]);

    await user.keyboard("{Enter}");
    await settleReads();
    expect(calls.filter(([method]) => method === "job.add")).toHaveLength(1);
  });
});
