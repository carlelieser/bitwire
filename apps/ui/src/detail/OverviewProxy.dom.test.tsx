import { cleanup, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { EngineApi, type JobErrorView, type SettingLayer } from "../engine/rpc.gen";
import { failedJob, rowOf } from "../testing/signIn";
import { person, settleReads } from "../testing/user";
import { Overview } from "./Overview";

const NOT_SET = "The manual proxy has no host or port, so Bitwire won't connect. Set both in Settings → Proxies.";
const NOT_SET_BY_POLICY = "Your organization's settings turned on a manual proxy with no host or port, so Bitwire won't connect. Set both in Settings → Proxies, or ask whoever manages this computer.";

const notSet: JobErrorView = { kind: "network", message: "request to files.example failed: the manual proxy has no host or port", detail: "proxy_not_set" };

/** An engine whose `settings.get` says `layer` sets `proxy.mode`, or fails when `layer` is absent. */
function engine(layer?: SettingLayer) {
  const methods: string[] = [];
  const api = new EngineApi({
    call: (method) => {
      methods.push(method);
      if (method !== "settings.get") {
        return Promise.resolve({ jobs: [] });
      }
      return layer === undefined ? Promise.reject(new Error("no settings")) : Promise.resolve({ sources: { "proxy.mode": { layer } } });
    },
  });
  return { api, methods };
}

async function show(layer?: SettingLayer, error: JobErrorView = notSet) {
  const onOpenSettings = vi.fn();
  const onCommand = vi.fn();
  const { api, methods } = engine(layer);
  const row = rowOf(failedJob(error, "https://files.example/a.iso"));
  render(() => <Overview api={api} row={row} detail={undefined} queueName={undefined} sizeBase={1000} isDisabled={false} onCommand={onCommand} onReveal={() => undefined} onOpenSettings={onOpenSettings} />);
  await settleReads();
  return { onOpenSettings, onCommand, methods, alert: () => screen.getByRole("alert") };
}

describe("the problem alert of a manual proxy with no host or port", () => {
  it("says Bitwire won't connect and where to set both, when the mode is not the policy's", async () => {
    const { alert } = await show("environment");

    expect(alert().textContent).toContain(NOT_SET);
  });

  it("says the organization's settings turned it on, when the policy sets the mode", async () => {
    const { alert, methods } = await show("policy");

    expect(alert().textContent).toContain(NOT_SET_BY_POLICY);
    expect(methods).toEqual(["settings.get"]);
  });

  it("keeps the first words when the settings can't be read", async () => {
    const { alert } = await show(undefined);

    expect(alert().textContent).toContain(NOT_SET);
  });

  it("never names a proxy, so no empty host shows", async () => {
    for (const layer of ["stored", "policy"] as const) {
      const { alert } = await show(layer);

      expect(alert().textContent).not.toMatch(/\bthe proxy\b/i);
      cleanup();
    }
  });

  it("offers Open proxy settings as its one action, which opens Settings at Proxies from a pointer", async () => {
    const { alert, onOpenSettings, onCommand } = await show("stored");
    const actions = [...alert().querySelectorAll("button")].map((button) => button.textContent);

    await person().click(screen.getByRole("button", { name: "Open proxy settings" }));

    expect(actions).toEqual(["Open proxy settings"]);
    expect(onOpenSettings).toHaveBeenCalledExactlyOnceWith("proxies");
    expect(onCommand).not.toHaveBeenCalled();
  });

  it("opens Settings at Proxies from the keyboard", async () => {
    const { onOpenSettings } = await show("stored");
    screen.getByRole("button", { name: "Open proxy settings" }).focus();

    await person().keyboard("{Enter}");

    expect(onOpenSettings).toHaveBeenCalledExactlyOnceWith("proxies");
  });

  it("asks for no settings for any other failure", async () => {
    const { methods } = await show("policy", { kind: "network", message: "the connection was reset" });

    expect(methods).toEqual([]);
  });
});
