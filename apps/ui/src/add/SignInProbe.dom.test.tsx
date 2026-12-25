import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { isUnavailable, person, settleReads } from "../testing/user";
import { PROBE_DELAY_MS } from "./prober";
import { AddDialog } from "./AddDialog";

const WALLED = "https://files.example/needs-sign-in.iso";
const PLAIN = "http://files.example/needs-sign-in.iso";
const BROKEN = "https://files.example/broken.iso";
const SECRET = "pa55-s3cret-w0rd";

async function open(link: string) {
  const { api, calls, transport } = await fakeApi("request-options");
  render(() => (
    <AddDialog api={api} transport={transport} isStandalone={false} initial={link} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />
  ));
  await settleReads();
  return { user: person(), calls };
}

const row = () => screen.getAllByRole("listitem")[0] as HTMLElement;
const download = () => screen.getByRole("button", { name: "Download" }) as HTMLButtonElement;
const field = (label: string) => screen.getByLabelText(label) as HTMLInputElement;
const probes = (calls: [string, unknown][]) => calls.filter(([method]) => method === "job.probe").map(([, params]) => params as { options?: { credentials?: object } });

async function typeSignIn(user: ReturnType<typeof person>, password = SECRET) {
  await user.click(field("User name"));
  await user.type(field("User name"), "ann");
  fireEvent.input(field("Password"), { target: { value: password } });
}

describe("a link that needs a sign-in", () => {
  it("fails the row as sign-in required, opens its sign-in, and keeps Download off", async () => {
    await open(WALLED);

    expect(within(row()).getByText("Sign-in required")).toBeTruthy();
    expect(within(row()).getByText("401 Unauthorized")).toBeTruthy();
    expect(field("User name")).toBeTruthy();
    expect(isUnavailable(download())).toBe(true);
  });

  it("does not send the sign-in while it is typed, however long the pause", async () => {
    const { user, calls } = await open(WALLED);

    await typeSignIn(user);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS * 3);

    expect(probes(calls)).toHaveLength(1);
    expect(isUnavailable(download())).toBe(true);
  });

  it("probes with the sign-in when focus leaves the fields, and the row is checked and can be added", async () => {
    const { user, calls } = await open(WALLED);
    await typeSignIn(user);

    field("Password").focus();
    await user.tab();
    await user.tab();
    await settleReads();

    expect(probes(calls)).toHaveLength(2);
    expect(probes(calls)[1]?.options?.credentials).toEqual({ scheme: "password", userName: "ann", password: SECRET });
    expect((within(row()).getByRole("checkbox") as HTMLInputElement).checked).toBe(true);
    expect(isUnavailable(download())).toBe(false);
    expect(document.body.innerHTML).not.toContain(SECRET);
  });

  it("does not probe when focus leaves a sign-in that is half typed", async () => {
    const { user, calls } = await open(WALLED);
    await user.type(field("User name"), "ann");

    await user.tab();
    await settleReads();

    expect(probes(calls)).toHaveLength(1);
  });

  it("probes with the sign-in on the row's Sign in", async () => {
    const { user, calls } = await open(WALLED);
    fireEvent.input(field("User name"), { target: { value: "ann" } });
    fireEvent.input(field("Password"), { target: { value: SECRET } });

    await user.click(within(row()).getByRole("button", { name: "Sign in" }));
    await settleReads();

    expect(probes(calls)[1]?.options?.credentials).toMatchObject({ userName: "ann" });
    expect(isUnavailable(download())).toBe(false);
  });

  it("keeps the sign-in in later probes until it is edited", async () => {
    const { user, calls } = await open(WALLED);
    await typeSignIn(user);
    await user.click(within(row()).getByRole("button", { name: "Sign in" }));
    await settleReads();

    await user.type(field("User agent"), "A");
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    expect(probes(calls).at(-1)?.options?.credentials).toBeDefined();

    await user.type(field("User name"), "x");
    await user.type(field("User agent"), "B");
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    expect(probes(calls).at(-1)?.options?.credentials).toBeUndefined();
  });
});

describe("a sign-in refused for an http link", () => {
  it("is let through by Allow sending it unencrypted: the row probes again with it and can be added", async () => {
    const { user, calls } = await open(PLAIN);
    await typeSignIn(user);

    fireEvent.focusOut(field("Password"));
    await user.click(screen.getByRole("checkbox", { name: "Allow sending it unencrypted" }));
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);
    await settleReads();

    expect(probes(calls).at(-1)?.options?.credentials).toMatchObject({ userName: "ann", allowUnencrypted: true });
    expect(within(row()).queryByText("Options refused")).toBeNull();
    expect(isUnavailable(download())).toBe(false);
  });
});

describe("Retry on a link that failed for another reason", () => {
  it("sends the sign-in typed, which a pause in typing did not", async () => {
    const { user, calls } = await open(BROKEN);
    await user.click(screen.getByRole("button", { name: /Advanced/ }));
    await typeSignIn(user);

    await user.click(within(row()).getByRole("button", { name: "Retry" }));
    await settleReads();

    expect(probes(calls)[0]?.options).toBeUndefined();
    expect(probes(calls)[1]?.options?.credentials).toBeDefined();
  });
});
