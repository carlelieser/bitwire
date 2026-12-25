// P-125 item 3 (#419): what a person selects and copies from a sentence with a
// value in it carries no direction mark, and the value still has its own
// direction run, as an isolating element.

import { cleanup, render } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { ToastHost } from "./ToastHost";
import { ToastQueue } from "./toasts";
import { startWithDefaultSettings } from "../engine/failure";
import { StatusText } from "../engine/StatusText";

afterEach(cleanup);

const MARKS = /[\u200E\u200F\u2066-\u2069]/u;
const FILE = "config.toml.broken-2026-12-25";
const SENTENCE = `Started with default settings. Your previous settings were saved as ${FILE}.`;

/** What a person gets by selecting everything in `element` and copying. */
function copiedFrom(element: Element): string {
  const selection = window.getSelection();
  selection?.selectAllChildren(element);
  return selection?.toString() ?? "";
}

async function toastFor(file: string): Promise<{ message: HTMLElement; host: HTMLElement }> {
  const queue = new ToastQueue();
  const shell = { startWithDefaultSettings: () => Promise.resolve({ kind: "started" as const, savedAs: file }), revealSetAsideSettings: () => Promise.resolve() };
  await startWithDefaultSettings(shell, queue, 0);
  const { container } = render(() => <ToastHost queue={queue} />);
  return { message: container.querySelector<HTMLElement>(".bw-toast-message") as HTMLElement, host: container };
}

describe("the toast after Start with default settings (#419)", () => {
  it("reads exactly the documented sentence", async () => {
    const { message } = await toastFor(FILE);

    expect(message.textContent).toBe(SENTENCE);
  });

  it("copies with no direction mark", async () => {
    const { message } = await toastFor(FILE);

    expect(copiedFrom(message)).toBe(SENTENCE);
    expect(MARKS.test(copiedFrom(message))).toBe(false);
  });

  it("sets the file name in its own direction run through an element, whatever script it is in", async () => {
    const { message } = await toastFor("تقرير.toml");

    expect([...message.querySelectorAll("bdi")].map((run) => run.textContent)).toEqual(["تقرير.toml"]);
    expect(MARKS.test(message.textContent ?? "")).toBe(false);
  });
});

describe("the status bar", () => {
  it("copies clean, where the engine's versions are placed", () => {
    const { container } = render(() => <StatusText connection={{ kind: "connected", info: { engine: "0.1.0", apiVersion: 3 } } as never} />);

    expect(copiedFrom(container)).toBe("Connected · engine 0.1.0, API 3");
  });
});
