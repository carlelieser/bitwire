// The add dialog where the engine has no plugins, pinned to what it drew
// and sent before plugin fields: its page with one row and with several,
// and the `job.probe`, `queue.list`, and `job.add` calls in order with their
// params. The fixtures under __fixtures__ were written by this same test on
// a worktree of the branch these fields build on, before any of them; its
// calls were the same on main, its page only without main's title span,
// which that branch draws for a plugin's content alone.

import { cleanup, render, screen } from "@solidjs/testing-library";
import type { JSX } from "solid-js";
import { afterEach, describe, expect, it } from "vitest";

import { PluginsProvider } from "../plugins/context";
import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const RELEASE = "https://github.com/acme/tool/releases/tag/v2.iso";
const PLAIN = "https://files.example/plain.zip";
const PINNED: ReadonlySet<string> = new Set(["job.probe", "queue.list", "job.add"]);

type Wrap = (dialog: () => JSX.Element) => JSX.Element;

const bare: Wrap = (dialog) => dialog();
const withEngineGateway: Wrap = (dialog) => <PluginsProvider>{dialog()}</PluginsProvider>;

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
  return { drawn, calls: JSON.stringify(calls.filter(([method]) => PINNED.has(method)), null, 2) };
}

afterEach(cleanup);

describe.each([
  ["without a plugins provider", bare],
  ["with the engine's gateway", withEngineGateway],
])("the add dialog without plugins, %s", (_, wrap) => {
  it("draws one row as main does and sends the same calls", async () => {
    const shown = await run(RELEASE, wrap);
    await expect(shown.drawn).toMatchFileSnapshot("__fixtures__/without-plugins.one-row.html");
    await expect(shown.calls).toMatchFileSnapshot("__fixtures__/without-plugins.one-row.calls.json");
  });

  it("draws several rows as main does and sends the same calls", async () => {
    const shown = await run(`${RELEASE}\n${PLAIN}`, wrap);
    await expect(shown.drawn).toMatchFileSnapshot("__fixtures__/without-plugins.rows.html");
    await expect(shown.calls).toMatchFileSnapshot("__fixtures__/without-plugins.rows.calls.json");
  });
});
