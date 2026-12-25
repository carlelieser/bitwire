// Settings → Plugins: a package chosen with **Install from file…** whose
// path isn't valid text is told in a toast and never read (#617, P-151).

import { render, screen } from "@solidjs/testing-library";
import { afterEach, expect, it } from "vitest";

import { toasts } from "../../components";
import { answerReads, pluginWindow } from "../../testing/pluginWindow";
import { person, settleReads } from "../../testing/user";
import { PluginsSection } from "./PluginsSection";

afterEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

it("says in one toast with no action that a chosen package whose path isn't valid text wasn't added, and reads nothing", async () => {
  const window = pluginWindow();
  const asked: true[] = [];
  render(() => window.wrap(() => <PluginsSection choosePackage={async () => (asked.push(true), { kind: "not_unicode" } as const)} />));
  await answerReads(window.plugins, []);

  await person().click(screen.getByRole("button", { name: "Install from file…" }));
  await settleReads();

  expect(asked).toEqual([true]);
  expect(window.plugins.waiting("inspect")).toEqual([]);
  expect(toasts.items.map((toast) => [toast.message, toast.action])).toEqual([["The file you chose has characters Bitwire can't read in its name, or in a folder above it, so it wasn't installed. Rename it, then install it again.", undefined]]);
});
