import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { plain } from "../i18n";
import { copier } from "./copy";

const messages = (queue: ToastQueue) => queue.items.map((toast) => plain(toast.message));

describe("copier", () => {
  it("confirms a successful copy with a toast naming what was copied", async () => {
    const queue = new ToastQueue();
    await copier(() => Promise.resolve(), queue)("https://example.com/a.iso", "URL");

    expect(messages(queue)).toEqual(["Copied URL"]);
  });

  it("writes the text with no direction mark, whatever it holds", async () => {
    const written: string[] = [];

    await copier((text) => Promise.resolve(void written.push(text)), new ToastQueue())("\u2068https://example.com/\u200Fa.iso\u2069\u2066", "URL");

    expect(written).toEqual(["https://example.com/a.iso"]);
  });

  it("says what could not be copied and why when the write fails", async () => {
    const queue = new ToastQueue();
    await copier(() => Promise.reject(new Error("the document is not focused")), queue)("https://example.com/a.iso", "URL");

    expect(messages(queue)).toEqual(["Couldn't copy the URL: the document is not focused"]);
  });
});
