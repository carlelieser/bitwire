// Where the focus goes when the connection banner goes in the small windows:
// to the window's first field (DESIGN, "Focus"; P-145).

import { render, screen } from "@solidjs/testing-library";
import type { JSX } from "solid-js";
import { afterEach, describe, expect, it } from "vitest";

import { AddWindow } from "../add/AddWindow";
import { toasts } from "../components/toasts";
import { LimitWindow } from "../limits/LimitWindow";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { useBrowserFocus } from "../testing/browserFocus";
import { person, settleReads } from "../testing/user";
import type { EngineTransport } from "./transport";

useBrowserFocus();
afterEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

const NOW = 1_800_000_000;

/** The preview's shell, which has the whole of the shell's shape, with the text waiting for the add window. */
function fakeShell(addText: string): Shell {
  const scenario = SCENARIOS["request-options"];
  const channel = new BroadcastChannel("banner-focus-small");
  return createFakeShell({ desktop: scenario.desktop, leftOver: scenario.leftOver, channel, addText, updateResult: scenario.updateResult, openSettings: () => undefined }, []).shell;
}

/** A small window over an engine that goes away when `drop` is called and answers Restart engine. */
async function openDropped(scenario: keyof typeof SCENARIOS, window: (transport: EngineTransport) => JSX.Element) {
  let drop = () => {};
  const engine = new FakeEngine(SCENARIOS[scenario], NOW);
  const transport = new FakeTransport(engine, { kind: "drops", afterMs: 1, recoversOn: 1 }, { after: (run) => void (drop = run) });
  // A toast with an action is on the page before the window's own controls: the first thing that can take focus is not the window's field.
  toasts.show({ message: "Added", action: { label: "Undo", onClick: () => undefined } });
  render(() => window(transport));
  await settleReads();
  return { drop: () => (drop(), settleReads()) };
}

/** The person's last place is a button that then can't take focus, so the focus goes to the window's own place. */
async function pressRestartFromDisabled(window: { drop: () => Promise<void> }, name: string): Promise<void> {
  const cancel = screen.getByRole("button", { name }) as HTMLButtonElement;
  cancel.focus();
  await window.drop();
  cancel.disabled = true;
  screen.getByRole("button", { name: "Restart engine" }).focus();
  await person().keyboard("{Enter}");
  await settleReads();
}

describe("focus when the banner goes in the Custom speed limit window", () => {
  it("goes to the number field, not the first thing that can take focus (P-145)", async () => {
    const shell = fakeShell("");
    const window = await openDropped("limit-custom", (transport) => <LimitWindow transport={transport} shell={shell} />);

    await pressRestartFromDisabled(window, "Cancel");

    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Speed limit" }));
  });
});

describe("focus when the banner goes in the add window", () => {
  it("goes to the links field, not the first thing that can take focus (P-145)", async () => {
    const shell = fakeShell("https://files.example/new.iso");
    const window = await openDropped("request-options", (transport) => <AddWindow transport={transport} shell={shell} />);

    await pressRestartFromDisabled(window, "Cancel");

    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Links" }));
  });
});
