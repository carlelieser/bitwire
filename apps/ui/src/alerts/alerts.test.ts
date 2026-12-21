import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import type { CopiedLink } from "../clipboard/links";
import type { JobStateEvent, JobView } from "../engine/rpc.gen";
import type { NotificationContent, NotificationKind } from "../notify/types";
import { presentOffer } from "./clipboardOffers";
import { jobAlerts } from "./jobAlerts";

function job(state: JobView["state"]): JobView {
  return { id: "j1", queue: "q1", name: "disk.iso", input: "https://a.example/disk.iso", state, completedBytes: 0, createdAt: 0 };
}

function stateEvent(previous: JobView["state"], state: JobView["state"]) {
  const params: JobStateEvent = { id: "j1", job: job(state), previous, seq: 1 };
  return { method: "job.state", params };
}

function recorder() {
  const posted: [NotificationKind, NotificationContent][] = [];
  const activations: Array<(action: string) => void> = [];
  const notifier = {
    post: async (kind: NotificationKind, content: NotificationContent, onActivated?: (action: string) => void) => {
      posted.push([kind, content]);
      if (onActivated !== undefined) {
        activations.push(onActivated);
      }
    },
  };
  return { posted, activations, notifier };
}

describe("job notifications", () => {
  it("tell of a job that finishes while nobody looks", () => {
    const { posted, notifier } = recorder();

    jobAlerts(notifier, () => true)(stateEvent("active", "complete"));

    expect(posted.map(([kind, content]) => [kind, content.title])).toEqual([["finished", "disk.iso finished"]]);
  });

  it("tell of a job that fails", () => {
    const { posted, notifier } = recorder();

    jobAlerts(notifier, () => true)(stateEvent("active", "failed"));

    expect(posted.map(([kind]) => kind)).toEqual(["failed"]);
  });

  it("stay quiet while the person looks at the window", () => {
    const { posted, notifier } = recorder();

    jobAlerts(notifier, () => false)(stateEvent("active", "complete"));

    expect(posted).toEqual([]);
  });

  it("stay quiet for other states, other events, and a state that did not change", () => {
    const { posted, notifier } = recorder();
    const react = jobAlerts(notifier, () => true);

    react(stateEvent("queued", "active"));
    react(stateEvent("active", "paused"));
    react(stateEvent("complete", "complete"));
    react({ method: "job.progress", params: {} });

    expect(posted).toEqual([]);
  });
});

const LINK: CopiedLink = { url: "https://mirror.example/disk.iso", filename: "disk.iso", host: "mirror.example" };

function offers(over: { isAttended: boolean }) {
  const { posted, activations, notifier } = recorder();
  const toasts = new ToastQueue();
  const calls: string[] = [];
  const present = presentOffer({
    notifier,
    toasts,
    isAttended: () => over.isAttended,
    add: (text) => void calls.push(`add ${text}`),
    showWindow: async () => void calls.push("show"),
  });
  return { posted, activations, toasts, calls, present };
}

describe("an offer of a copied link", () => {
  it("is a toast with Download while the window is in front", () => {
    const { toasts, posted, calls, present } = offers({ isAttended: true });

    present([LINK]);

    const [toast] = toasts.items;
    expect([toast?.message, toast?.action?.label]).toEqual(["Copied link: disk.iso · mirror.example", "Download"]);
    expect(posted).toEqual([]);
    toast?.action?.onClick();
    expect(calls).toEqual([`add ${LINK.url}`]);
  });

  it("is a notification while the window is hidden or behind, and shows no toast", () => {
    const { toasts, posted, present } = offers({ isAttended: false });

    present([LINK]);

    expect(toasts.items).toEqual([]);
    expect(posted.map(([kind, content]) => [kind, content.title])).toEqual([["clipboard", "Download disk.iso?"]]);
  });

  it("brings the window forward and then adds, when the notification is activated", async () => {
    const { activations, calls, present } = offers({ isAttended: false });
    present([LINK, { ...LINK, url: "https://mirror.example/b.iso" }]);

    activations[0]?.("download");
    await Promise.resolve();
    await Promise.resolve();

    expect(calls).toEqual(["show", `add ${LINK.url}\nhttps://mirror.example/b.iso`]);
  });

  it("counts several links in the toast", () => {
    const { toasts, present } = offers({ isAttended: true });

    present([LINK, { ...LINK, url: "https://mirror.example/b.iso" }]);

    expect(toasts.items[0]?.message).toBe("Copied 2 links");
  });
});
