import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { MAX_TOASTS, TOAST_MS, ToastQueue } from "./toasts";

const messages = (queue: ToastQueue) => queue.items.map((toast) => toast.message);

describe("ToastQueue", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("dismisses a toast after five seconds", () => {
    const queue = new ToastQueue();
    queue.show({ message: "Copied link" });

    vi.advanceTimersByTime(TOAST_MS - 1);
    expect(messages(queue)).toEqual(["Copied link"]);
    vi.advanceTimersByTime(1);
    expect(messages(queue)).toEqual([]);
  });

  it("stacks at most three, dropping the oldest", () => {
    const queue = new ToastQueue();
    ["a", "b", "c", "d"].forEach((message) => queue.show({ message }));

    expect(queue.items).toHaveLength(MAX_TOASTS);
    expect(messages(queue)).toEqual(["b", "c", "d"]);
  });

  it("makes room with the oldest toast that has no action, so an Undo stays", () => {
    const queue = new ToastQueue();
    const undo = { label: "Undo", onClick: () => undefined };
    queue.show({ message: "Added a", action: undo });
    ["b", "c", "d"].forEach((message) => queue.show({ message }));

    expect(messages(queue)).toEqual(["Added a", "c", "d"]);
  });

  it("drops the oldest when a toast with an action finds only toasts with one", () => {
    const queue = new ToastQueue();
    const undo = { label: "Undo", onClick: () => undefined };
    ["a", "b", "c", "d"].forEach((message) => queue.show({ message, action: undo }));

    expect(messages(queue)).toEqual(["b", "c", "d"]);
  });

  it("holds a toast without an action while three with one show, and shows it once one goes", () => {
    const queue = new ToastQueue();
    const undo = { label: "Undo", onClick: () => undefined };
    const first = queue.show({ message: "a", action: undo });
    ["b", "c"].forEach((message) => queue.show({ message, action: undo }));

    queue.show({ message: "told" });
    expect(messages(queue)).toEqual(["a", "b", "c"]);

    queue.dismiss(first);
    expect(messages(queue)).toEqual(["b", "c", "told"]);
    vi.advanceTimersByTime(TOAST_MS);
    expect(messages(queue)).toEqual([]);
  });

  it("keeps the last three of five waiting toasts, each shown for its full time once the Undo toasts close", () => {
    const queue = new ToastQueue();
    const undo = { label: "Undo", onClick: () => undefined };
    ["u1", "u2", "u3"].forEach((message) => queue.show({ message, action: undo }));
    ["n1", "n2", "n3", "n4", "n5"].forEach((message) => queue.show({ message }));

    expect(messages(queue)).toEqual(["u1", "u2", "u3"]);
    vi.advanceTimersByTime(TOAST_MS);
    expect(messages(queue)).toEqual(["n3", "n4", "n5"]);
    vi.advanceTimersByTime(TOAST_MS - 1);
    expect(messages(queue)).toEqual(["n3", "n4", "n5"]);
    vi.advanceTimersByTime(1);
    expect(messages(queue)).toEqual([]);
  });

  it("keeps both older Undo toasts when a new one finds two of them and one without an action", () => {
    const queue = new ToastQueue();
    const undo = { label: "Undo", onClick: () => undefined };
    queue.show({ message: "u1", action: undo });
    queue.show({ message: "told" });
    queue.show({ message: "u2", action: undo });

    queue.show({ message: "u3", action: undo });

    expect(messages(queue)).toEqual(["u1", "u2", "u3"]);
  });

  it("keeps the time left while hovered and resumes on leave", () => {
    const queue = new ToastQueue();
    const id = queue.show({ message: "Hold me" });

    vi.advanceTimersByTime(3000);
    queue.hold(id, "pointer");
    vi.advanceTimersByTime(60_000);
    expect(messages(queue)).toEqual(["Hold me"]);

    queue.release(id, "pointer");
    vi.advanceTimersByTime(1999);
    expect(messages(queue)).toEqual(["Hold me"]);
    vi.advanceTimersByTime(1);
    expect(messages(queue)).toEqual([]);
  });

  it("stays while either hover or focus holds it", () => {
    const queue = new ToastQueue();
    const id = queue.show({ message: "Both" });
    queue.hold(id, "pointer");
    queue.hold(id, "focus");

    queue.release(id, "pointer");
    vi.advanceTimersByTime(TOAST_MS * 2);
    expect(messages(queue)).toEqual(["Both"]);

    queue.release(id, "focus");
    vi.advanceTimersByTime(TOAST_MS);
    expect(messages(queue)).toEqual([]);
  });

  it("dismisses on request and tells subscribers about every change", () => {
    const queue = new ToastQueue();
    const seen: number[] = [];
    const unsubscribe = queue.subscribe(() => seen.push(queue.items.length));
    const id = queue.show({ message: "One" });
    queue.dismiss(id);
    unsubscribe();
    queue.show({ message: "Unseen" });

    expect(seen).toEqual([1, 0]);
  });

  it("runs the newest action with a label, as its button would", () => {
    const queue = new ToastQueue();
    const ran: string[] = [];
    queue.show({ message: "first", action: { label: "Undo", onClick: () => ran.push("first") } });
    queue.show({ message: "second", action: { label: "Undo", onClick: () => ran.push("second") } });
    queue.show({ message: "third" });

    expect(queue.runNewest("Undo")).toBe(true);
    expect(ran).toEqual(["second"]);
    expect(messages(queue)).toEqual(["first", "third"]);
    expect(queue.runNewest("Details")).toBe(false);
  });
});

describe("ToastQueue shelving warnings across Start failed (P-163)", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("takes the warnings showing off, and shows them again once, for the full five seconds", () => {
    const queue = new ToastQueue();
    queue.show({ message: "Plain" });
    queue.show({ message: "May have", severity: "warning" });
    vi.advanceTimersByTime(TOAST_MS - 1_000);

    queue.shelve();
    expect(messages(queue)).toEqual(["Plain"]);
    vi.advanceTimersByTime(60_000);
    queue.unshelve();
    expect(messages(queue)).toEqual(["May have"]);
    vi.advanceTimersByTime(TOAST_MS - 1);
    expect(messages(queue)).toEqual(["May have"]);
    vi.advanceTimersByTime(1);
    expect(messages(queue)).toEqual([]);
    queue.unshelve();
    expect(messages(queue)).toEqual([]);
  });

  it("does the same for a warning waiting for room, and not for one that had expired", () => {
    const queue = new ToastQueue();
    queue.show({ message: "Expired", severity: "warning" });
    vi.advanceTimersByTime(TOAST_MS);
    for (const label of ["a", "b", "c"]) {
      queue.show({ message: label, action: { label: "Undo", onClick: () => undefined } });
    }
    queue.show({ message: "Waiting", severity: "warning" });
    expect(messages(queue)).toEqual(["a", "b", "c"]);

    queue.shelve();
    queue.dismiss(queue.items[0]?.id ?? 0);
    expect(messages(queue)).toEqual(["b", "c"]);
    queue.unshelve();

    expect(messages(queue)).toEqual(["b", "c", "Waiting"]);
  });
});
