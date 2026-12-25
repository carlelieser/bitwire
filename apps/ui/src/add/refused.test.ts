import { createRoot } from "solid-js";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ToastQueue } from "../components/toasts";
import { plain } from "../i18n";
import { NAME_LIMIT, showStartRefusals } from "./refused";

const SAID = " isn't on one of this computer's own drives, so Bitwire didn't open it. Copy it to one, then open it.";

/** A shell holding `waiting` when the window starts, that can send more later. */
function shell(waiting: string[], waitingEmpty: string[] = [], waitingNotUnicode: number[] = [], waitingElsewhere: string[] = []) {
  let listener: ((names: string[]) => void) | undefined;
  let emptyListener: ((names: string[]) => void) | undefined;
  let elsewhereListener: ((names: string[]) => void) | undefined;
  let notUnicodeListener: ((counts: number[]) => void) | undefined;
  return {
    send: (names: string[]) => listener?.(names),
    sendEmpty: (names: string[]) => emptyListener?.(names),
    sendElsewhere: (names: string[]) => elsewhereListener?.(names),
    sendNotUnicode: (counts: number[]) => notUnicodeListener?.(counts),
    source: {
      onStartElsewhere: (heard: (names: string[]) => void) => {
        elsewhereListener = heard;
        waitingElsewhere.length > 0 && heard(waitingElsewhere);
        return () => (elsewhereListener = undefined);
      },
      onStartNotUnicode: (heard: (counts: number[]) => void) => {
        notUnicodeListener = heard;
        waitingNotUnicode.length > 0 && heard(waitingNotUnicode);
        return () => (notUnicodeListener = undefined);
      },
      onStartRefused: (heard: (names: string[]) => void) => {
        listener = heard;
        waiting.length > 0 && heard(waiting);
        return () => (listener = undefined);
      },
      onStartEmpty: (heard: (names: string[]) => void) => {
        emptyListener = heard;
        waitingEmpty.length > 0 && heard(waitingEmpty);
        return () => (emptyListener = undefined);
      },
    },
  };
}

function shown(source: ReturnType<typeof shell>["source"]) {
  const queue = new ToastQueue();
  const dispose = createRoot((stop) => (showStartRefusals(source, queue), stop));
  return { messages: () => queue.items.map((toast) => [plain(toast.message), toast.action]), dispose };
}

describe("lists with no link a start gave", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("are each told in an info toast with no action, by the file's own name", () => {
    const { messages } = shown(shell([], ["links.txt"]).source);

    expect(messages()).toEqual([["links.txt has no links to add.", undefined]]);
  });

  it("sent later are told too, and a name is cleaned as a refused one is", () => {
    const later = shell([]);
    const { messages } = shown(later.source);

    later.sendEmpty(["evil\u202Etxt.exe\n.txt"]);

    expect(messages().map(([text]) => text)).toEqual(["eviltxt.exe.txt has no links to add."]);
  });

  it("are no longer heard once the window is gone", () => {
    const later = shell([]);
    const { messages, dispose } = shown(later.source);

    dispose();
    later.sendEmpty(["links.txt"]);

    expect(messages()).toEqual([]);
  });
});

describe("lists whose every link is on another host (P-149, #610)", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const NONE = (name: string) => `None of the links in ${name} can be added: they name files that aren't on one of this computer's own drives.`;

  it("are each told in an info toast with no action, by the file's own name, not as having no links", () => {
    const { messages } = shown(shell([], [], [], ["links.txt", "more.txt"]).source);

    expect(messages()).toEqual([
      [NONE("links.txt"), undefined],
      [NONE("more.txt"), undefined],
    ]);
  });

  it("sent later are told too, with the name cleaned, and no longer once the window is gone", () => {
    const later = shell([]);
    const { messages, dispose } = shown(later.source);

    later.sendElsewhere(["evil\u202Etxt.exe\n.txt"]);
    dispose();
    later.sendElsewhere(["after.txt"]);

    expect(messages().map(([text]) => text)).toEqual([NONE("eviltxt.exe.txt")]);
  });
});

describe("files a start was given on another host", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("are each told in a toast by the file's own name, with no action", () => {
    const { messages } = shown(shell(["links.txt", "notes.iso"]).source);

    expect(messages()).toEqual([
      ["links.txt" + SAID, undefined],
      ["notes.iso" + SAID, undefined],
    ]);
  });

  it("sent later are told too, and the toasts' own limit keeps the newest three", () => {
    const later = shell([]);
    const { messages } = shown(later.source);

    later.send(["one.txt", "two.txt", "three.txt", "four.txt"]);

    expect(messages().map(([text]) => text)).toEqual(["two.txt", "three.txt", "four.txt"].map((name) => `${name}${SAID}`));
  });

  it("are named without control or direction characters, and a long name is cut with an ellipsis", () => {
    const long = "a".repeat(NAME_LIMIT + 10);
    const { messages } = shown(shell(["evil\u202Etxt.exe\n.iso", long]).source);

    expect(messages().map(([text]) => text)).toEqual([`eviltxt.exe.iso${SAID}`, `${"a".repeat(NAME_LIMIT - 1)}…${SAID}`]);
  });

  it("whose name didn't decode cleanly, which the shell sends as none, are told as a file passed to Bitwire (P-159)", () => {
    const { messages } = shown(shell(["", "notes.iso"]).source);

    expect(messages().map(([text]) => text)).toEqual([`A file passed to Bitwire${SAID}`, `notes.iso${SAID}`]);
  });

  it("are told apart from lists with no link, each by its own name", () => {
    const { messages } = shown(shell(["notes.iso"], ["empty.txt", "none.txt"]).source);

    expect(messages().map(([text]) => text)).toEqual([`notes.iso${SAID}`, "empty.txt has no links to add.", "none.txt has no links to add."]);
  });

  it("are no longer heard once the window is gone", () => {
    const later = shell([]);
    const { messages, dispose } = shown(later.source);

    dispose();
    later.send(["links.txt"]);

    expect(messages()).toEqual([]);
  });
});

describe("files a start, a second start or a drop gave whose path isn't valid text (#617, P-151)", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const ONE = "A file passed to Bitwire has characters Bitwire can't read in its name, or in a folder above it, so Bitwire didn't open it. Rename it, then open it again.";
  const TWO = "2 files passed to Bitwire have characters Bitwire can't read in their names, or in folders above them, so Bitwire didn't open them. Rename them, then open them again.";

  it("are told in one info toast with no action for each start, counting its files and naming none", () => {
    const { messages } = shown(shell([], [], [1, 2]).source);

    expect(messages()).toEqual([
      [ONE, undefined],
      [TWO, undefined],
    ]);
  });

  it("sent later are told too, and no longer once the window is gone", () => {
    const later = shell([]);
    const { messages, dispose } = shown(later.source);

    later.sendNotUnicode([2]);
    dispose();
    later.sendNotUnicode([1]);

    expect(messages()).toEqual([[TWO, undefined]]);
  });
});
