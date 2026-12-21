import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import type { JobView } from "../engine/rpc.gen";
import { createNotifier } from "./notifier";
import type { NotificationActivation, NotificationShell, OsNotification } from "./types";
import { added, copiedLinks, copiedLinksToast, failed, finished } from "./wording";

function job(name: string, over: Partial<JobView> = {}): JobView {
  return { id: `id-${name}`, queue: "q1", name, input: `https://a.example/${name}`, state: "complete", completedBytes: 0, createdAt: 0, ...over };
}

const LINK = { url: "https://mirror.example/pub/disk.iso", filename: "disk.iso", host: "mirror.example" };

describe("what a notification says", () => {
  it("names a finished download and offers Open and Reveal for its file", () => {
    const content = finished(job("disk.iso"));

    expect(content.title).toBe("disk.iso finished");
    expect(content.actions.map((action) => [action.label, action.effect])).toEqual([
      ["Open", { kind: "openJob", id: "id-disk.iso" }],
      ["Reveal", { kind: "revealJob", id: "id-disk.iso" }],
    ]);
    expect(content.effect).toEqual({ kind: "showJobs", ids: ["id-disk.iso"] });
  });

  it("says why a download failed in the words of the State column", () => {
    const content = failed(job("a.iso", { state: "failed", error: { kind: "disk_full" } }));

    expect(content.title).toBe("a.iso failed");
    expect(content.body).toMatch(/^Failed/);
    expect(content.actions.map((action) => action.label)).toEqual(["Show"]);
  });

  it("names one added download, or counts several, and shows them all", () => {
    expect(added([job("a.iso")]).title).toBe("Added a.iso");
    const several = added([job("a.iso"), job("b.iso")]);
    expect(several.title).toBe("Added 2 downloads");
    expect(several.actions[0]?.effect).toEqual({ kind: "showJobs", ids: ["id-a.iso", "id-b.iso"] });
  });

  it("asks Download {filename}? over the host for a copied link", () => {
    const content = copiedLinks([LINK]);

    expect([content.title, content.body]).toEqual(["Download disk.iso?", "mirror.example"]);
    expect(content.actions.map((action) => action.label)).toEqual(["Download"]);
  });

  it("counts several copied links and lists each host once", () => {
    const content = copiedLinks([LINK, { ...LINK, url: `${LINK.url}2`, filename: "b.iso" }, { ...LINK, host: "other.example" }]);

    expect([content.title, content.body]).toEqual(["Download 3 links?", "mirror.example, other.example"]);
  });

  it("words the toast for one copied link and for several", () => {
    expect(copiedLinksToast([LINK])).toBe("Copied link: disk.iso · mirror.example");
    expect(copiedLinksToast([LINK, LINK])).toBe("Copied 2 links");
  });
});

/** A shell that shows into a list and lets a test activate what it shows. */
function setup(over: { isOn?: boolean; refuses?: string } = {}) {
  const shown: OsNotification[] = [];
  const listeners = new Set<(activation: NotificationActivation) => void>();
  const shell: NotificationShell = {
    notify: async (notification) => {
      if (over.refuses !== undefined) {
        throw new Error(over.refuses);
      }
      shown.push(notification);
    },
    onNotificationActivated: (listener) => (listeners.add(listener), () => void listeners.delete(listener)),
    notificationPermission: async () => "granted",
    openNotificationSettings: async () => undefined,
  };
  let next = 0;
  const toasts = new ToastQueue();
  const { notifier, dispose } = createRoot((stop) => ({
    notifier: createNotifier({ shell, isOn: () => over.isOn ?? true, newId: () => `n${++next}`, toasts }),
    dispose: stop,
  }));
  return { notifier, shown, toasts, dispose, activate: (activation: NotificationActivation) => listeners.forEach((listener) => listener(activation)), listeners };
}

describe("the notifier", () => {
  it("shows a notification under a new id when its switch is on", async () => {
    const { notifier, shown } = setup();

    await notifier.post("finished", finished(job("a.iso")));

    expect(shown.map((notification) => [notification.id, notification.title])).toEqual([["n1", "a.iso finished"]]);
  });

  it("shows nothing when its switch is off", async () => {
    const { notifier, shown } = setup({ isOn: false });

    await notifier.post("finished", finished(job("a.iso")));

    expect(shown).toEqual([]);
  });

  it("tells what was activated, once, and ignores the activation of any other notification", async () => {
    const { notifier, activate } = setup();
    const heard: string[] = [];
    await notifier.post("clipboard", copiedLinks([LINK]), (action) => heard.push(action));

    activate({ id: "other", action: "download" });
    activate({ id: "n1", action: "download" });
    activate({ id: "n1", action: "download" });

    expect(heard).toEqual(["download"]);
  });

  it("stops listening when its owner goes", () => {
    const { listeners, dispose } = setup();
    expect(listeners.size).toBe(1);

    dispose();

    expect(listeners.size).toBe(0);
  });

  it("is not heard from when the system refuses, and says so only once", async () => {
    const { notifier, shown, toasts } = setup({ refuses: "Notifications are off." });

    await notifier.post("finished", finished(job("a.iso")));
    await notifier.post("failed", failed(job("b.iso")));

    expect(shown).toEqual([]);
    expect(toasts.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't show a notification: Notifications are off."]);
  });
});
