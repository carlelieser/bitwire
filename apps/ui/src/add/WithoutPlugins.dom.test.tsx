// The add dialog where the engine has no plugins, pinned to what main draws
// and sends: its page with one row and with several, and every call it makes
// to the engine, in order, with its params. The fixtures under __fixtures__
// were written by this same test on main, where the dialog has no plugin
// fields. A gateway that says plugins are unavailable is never called.

import { cleanup, render, screen } from "@solidjs/testing-library";
import type { JSX } from "solid-js";
import { afterEach, describe, expect, it } from "vitest";

import { PluginsProvider } from "../plugins/context";
import { engineGateway } from "../plugins/engineGateway";
import type { PluginGateway } from "../plugins/gateway";
import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const RELEASE = "https://github.com/acme/tool/releases/tag/v2.iso";
const PLAIN = "https://files.example/plain.zip";

type Wrap = (dialog: () => JSX.Element) => JSX.Element;

/** The engine's gateway, recording every method it is asked for. */
function spyGateway(called: string[]): PluginGateway {
  const recorded = Object.entries(engineGateway()).map(([name, member]) => {
    const spied = typeof member === "function" ? (...args: unknown[]) => (called.push(name), (member as (...each: unknown[]) => unknown)(...args)) : member;
    return [name, spied] as const;
  });
  return Object.fromEntries(recorded) as unknown as PluginGateway;
}

const gatewayCalls: string[] = [];
const bare: Wrap = (dialog) => dialog();
const withEngineGateway: Wrap = (dialog) => <PluginsProvider>{dialog()}</PluginsProvider>;
const withSpyGateway: Wrap = (dialog) => <PluginsProvider gateway={spyGateway(gatewayCalls)}>{dialog()}</PluginsProvider>;

/** The page as drawn, without the ids the component library numbers per page. */
const page = () => document.body.innerHTML.replace(/cl-\d+/g, "cl");

async function run(initial: string, wrap: Wrap) {
  const { api, calls, transport } = await fakeApi("all");
  render(() => wrap(() => <AddDialog api={api} transport={transport} initial={initial} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />));
  await settleReads();
  const user = person();
  if (initial.includes("\n")) {
    await user.click(screen.getAllByRole("listitem")[0] as HTMLElement);
    await settleReads();
  }
  const drawn = page();
  await user.click(screen.getByRole("button", { name: "Download" }));
  await settleReads();
  return { drawn, calls: JSON.stringify(calls, null, 2) };
}

afterEach(() => {
  cleanup();
  gatewayCalls.length = 0;
});

describe.each([
  ["without a plugins provider", bare],
  ["with the engine's gateway", withEngineGateway],
  ["with a gateway that says plugins are unavailable", withSpyGateway],
])("the add dialog without plugins, %s", (_, wrap) => {
  it("draws one row as main does and makes the same calls", async () => {
    const shown = await run(RELEASE, wrap);
    await expect(shown.drawn).toMatchFileSnapshot("__fixtures__/without-plugins.one-row.html");
    await expect(shown.calls).toMatchFileSnapshot("__fixtures__/without-plugins.one-row.calls.json");
    expect(gatewayCalls).toEqual([]);
  });

  it("draws several rows as main does and makes the same calls", async () => {
    const shown = await run(`${RELEASE}\n${PLAIN}`, wrap);
    await expect(shown.drawn).toMatchFileSnapshot("__fixtures__/without-plugins.rows.html");
    await expect(shown.calls).toMatchFileSnapshot("__fixtures__/without-plugins.rows.calls.json");
    expect(gatewayCalls).toEqual([]);
  });
});
