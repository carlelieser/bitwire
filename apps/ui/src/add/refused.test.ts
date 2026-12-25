import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ToastQueue } from "../components/toasts";
import { NAME_LIMIT, showStartRefusals } from "./refused";

const SAID = " isn't on a drive of this computer, so Bitwire didn't open it. Copy it to this computer, then open it.";

/** A shell holding `waiting` when the window starts, that can send more later. */
function shell(waiting: string[]) {
  let listener: ((names: string[]) => void) | undefined;
  return {
    send: (names: string[]) => listener?.(names),
    source: {
      onStartRefused: (heard: (names: string[]) => void) => {
        listener = heard;
        waiting.length > 0 && heard(waiting);
        return () => (listener = undefined);
      },
    },
  };
}

function shown(source: ReturnType<typeof shell>["source"]) {
  const queue = new ToastQueue();
  const dispose = createRoot((stop) => (showStartRefusals(source, queue), stop));
  return { messages: () => queue.items.map((toast) => [toast.message, toast.action]), dispose };
}

describe("files a start was given on another host", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("are each told in a toast by the file's own name, with no action", () => {
    const { messages } = shown(shell(["links.txt", "notes.iso"]).source);

    expect(messages()).toEqual([
      ["\u2068links.txt\u2069" + SAID, undefined],
      ["\u2068notes.iso\u2069" + SAID, undefined],
    ]);
  });

  it("sent later are told too, and the toasts' own limit keeps the newest three", () => {
    const later = shell([]);
    const { messages } = shown(later.source);

    later.send(["one.txt", "two.txt", "three.txt", "four.txt"]);

    expect(messages().map(([text]) => text)).toEqual(["two.txt", "three.txt", "four.txt"].map((name) => `\u2068${name}\u2069${SAID}`));
  });

  it("are named without control or direction characters, and a long name is cut with an ellipsis", () => {
    const long = "a".repeat(NAME_LIMIT + 10);
    const { messages } = shown(shell(["evil\u202Etxt.exe\n.iso", long]).source);

    expect(messages().map(([text]) => text)).toEqual([`\u2068eviltxt.exe.iso\u2069${SAID}`, `\u2068${"a".repeat(NAME_LIMIT - 1)}…\u2069${SAID}`]);
  });

  it("are no longer heard once the window is gone", () => {
    const later = shell([]);
    const { messages, dispose } = shown(later.source);

    dispose();
    later.send(["links.txt"]);

    expect(messages()).toEqual([]);
  });
});
