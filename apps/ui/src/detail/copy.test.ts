import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { copier } from "./copy";

const messages = (queue: ToastQueue) => queue.items.map((toast) => toast.message);

describe("copier", () => {
  it("confirms a successful copy with a toast naming what was copied", async () => {
    const queue = new ToastQueue();
    await copier(() => Promise.resolve(), queue)("https://example.com/a.iso", "URL");

    expect(messages(queue)).toEqual(["Copied URL"]);
  });

  it("says what could not be copied and why when the write fails", async () => {
    const queue = new ToastQueue();
    await copier(() => Promise.reject(new Error("the document is not focused")), queue)("https://example.com/a.iso", "URL");

    expect(messages(queue)).toEqual(["Couldn't copy the URL: the document is not focused"]);
  });
});
