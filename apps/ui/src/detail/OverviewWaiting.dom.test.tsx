// A job waiting to retry after a manual proxy with no host or port shows
// that failure's alert, as a failed one does; one waiting after any other
// failure shows none (P-130, P-157, #680).

import { cleanup, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { EngineApi, type JobErrorView, type JobView, type SettingLayer } from "../engine/rpc.gen";
import { job } from "../sidebar/fixtures";
import { rowOf } from "../testing/signIn";
import { person, settleReads } from "../testing/user";
import { Overview } from "./Overview";

const NOT_SET = "The manual proxy has no host or port, so Bitwire won't connect. Set both in Settings → Proxies.";
const NOT_SET_BY_POLICY = "Your organization's settings turned on a manual proxy with no host or port, so Bitwire won't connect. Set both in Settings → Proxies, or ask whoever manages this computer.";

const notSet: JobErrorView = { kind: "network", message: "request to files.example failed: the manual proxy has no host or port", detail: "proxy_not_set" };
const timedOut: JobErrorView = { kind: "network", message: "request to files.example failed: the connection timed out" };
const busy: JobErrorView = { kind: "http_status", message: "files.example answered 503" };

function waitingJob(lastError?: JobErrorView): JobView {
  return { ...job("j1", { state: "waiting", retryAt: 1_900_000_000 }), input: "https://files.example/a.iso", ...(lastError === undefined ? {} : { lastError }) };
}

/** An engine whose `settings.get` says `layer` sets `proxy.mode`. */
function engine(layer: SettingLayer) {
  const methods: string[] = [];
  const api = new EngineApi({
    call: (method) => {
      methods.push(method);
      return Promise.resolve(method === "settings.get" ? { sources: { "proxy.mode": { layer } } } : { jobs: [] });
    },
  });
  return { api, methods };
}

async function show(entry: JobView, layer: SettingLayer = "stored") {
  const onOpenSettings = vi.fn();
  const onCommand = vi.fn();
  const { api, methods } = engine(layer);
  render(() => <Overview api={api} row={rowOf(entry)} detail={undefined} queueName={undefined} sizeBase={1000} isDisabled={false} onCommand={onCommand} onOpenSettings={onOpenSettings} onReveal={() => undefined} />);
  await settleReads();
  return { onOpenSettings, onCommand, methods };
}

describe("the problem alert of a job waiting to retry", () => {
  it("is the proxy-not-set alert, with Open proxy settings as its one action, when the job waits after that failure", async () => {
    const { onOpenSettings, onCommand } = await show(waitingJob(notSet));
    const alert = screen.getByRole("alert");
    const actions = [...alert.querySelectorAll("button")].map((button) => button.textContent);

    await person().click(screen.getByRole("button", { name: "Open proxy settings" }));

    expect(alert.textContent).toContain(NOT_SET);
    expect(actions).toEqual(["Open proxy settings"]);
    expect(onOpenSettings).toHaveBeenCalledExactlyOnceWith("proxies");
    expect(onCommand).not.toHaveBeenCalled();
  });

  it("opens Settings at Proxies from the keyboard", async () => {
    const { onOpenSettings } = await show(waitingJob(notSet));
    screen.getByRole("button", { name: "Open proxy settings" }).focus();

    await person().keyboard("{Enter}");

    expect(onOpenSettings).toHaveBeenCalledExactlyOnceWith("proxies");
  });

  it("says the organization's settings turned the proxy on, when the policy sets the mode", async () => {
    const { methods } = await show(waitingJob(notSet), "policy");

    expect(screen.getByRole("alert").textContent).toContain(NOT_SET_BY_POLICY);
    expect(methods).toEqual(["settings.get"]);
  });

  it("is absent, and no settings are read, when the job waits after any other failure", async () => {
    for (const cause of [timedOut, busy]) {
      const { methods } = await show(waitingJob(cause), "policy");

      expect(screen.queryByRole("alert")).toBeNull();
      expect(methods).toEqual([]);
      cleanup();
    }
  });

  it("is absent when the job waits with no failure kept, as for the network", async () => {
    await show(waitingJob());

    expect(screen.queryByRole("alert")).toBeNull();
  });
});
