// A warning toast (P-122): an action the engine may or may not have done is
// shown in the warning style; every other toast stays plain.

import { cleanup, render } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { ToastHost } from "./ToastHost";
import { ToastQueue } from "./toasts";

afterEach(cleanup);

describe("a toast's severity", () => {
  it("marks a warning, and leaves a plain toast plain", () => {
    const queue = new ToastQueue();
    queue.show({ message: "Paused.", severity: "warning" });
    queue.show({ message: "Removed." });
    render(() => <ToastHost queue={queue} />);

    const toasts = [...document.querySelectorAll<HTMLElement>(".bw-toast")].map((toast) => [toast.textContent, toast.dataset.severity]);
    expect(toasts).toEqual([
      ["Paused.", "warning"],
      ["Removed.", undefined],
    ]);
  });
});
