import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { plain } from "../i18n";
import type { CopiedLink } from "../notify/types";
import { copiedLinksToast, createDesktopAlerts } from "./desktopAlerts";

const LINK: CopiedLink = { url: "https://mirror.example/disk.iso", filename: "disk.iso", host: "mirror.example" };

function setup() {
  const listeners = { offer: new Set<(links: CopiedLink[]) => void>(), failed: new Set<(cause: string) => void>(), refused: new Set<(cause: string) => void>(), notices: new Set<(notices: string[]) => void>() };
  const on = <T>(set: Set<T>) => (listener: T) => (set.add(listener), () => void set.delete(listener));
  const shell = { onClipboardOffer: on(listeners.offer), onClipboardFailed: on(listeners.failed), onNotificationRefused: on(listeners.refused), onNotices: on(listeners.notices) };
  const added: string[] = [];
  const toasts = new ToastQueue();
  const dispose = createRoot((stop) => (createDesktopAlerts({ shell, add: (text) => void added.push(text), toasts }), stop));
  const send = {
    offer: (links: CopiedLink[]) => listeners.offer.forEach((listener) => listener(links)),
    failed: (cause: string) => listeners.failed.forEach((listener) => listener(cause)),
    refused: (cause: string) => listeners.refused.forEach((listener) => listener(cause)),
    notices: (notices: string[]) => listeners.notices.forEach((listener) => listener(notices)),
  };
  return { toasts, added, send, listeners, dispose };
}

describe("an offer of a copied link", () => {
  it("is a toast whose Download adds the link as a paste does", () => {
    const { toasts, added, send } = setup();

    send.offer([LINK]);

    const [toast] = toasts.items;
    expect([toast?.message === undefined ? undefined : plain(toast.message), toast?.action?.label]).toEqual(["Copied link: disk.iso · mirror.example", "Download"]);
    toast?.action?.onClick();
    expect(added).toEqual([LINK.url]);
  });

  it("counts several links, and Download adds them all, one per line", () => {
    const { toasts, added, send } = setup();

    send.offer([LINK, { ...LINK, url: "https://mirror.example/b.iso", filename: "b.iso" }]);
    toasts.items[0]?.action?.onClick();

    expect(toasts.items[0]?.message === undefined ? undefined : plain(toasts.items[0].message)).toBe("Copied 2 links");
    expect(added).toEqual([`${LINK.url}\nhttps://mirror.example/b.iso`]);
  });

  it("is worded the same for one link and for several", () => {
    expect(plain(copiedLinksToast([LINK]))).toBe("Copied link: disk.iso · mirror.example");
    expect(plain(copiedLinksToast([LINK, LINK]))).toBe("Copied 2 links");
  });
});

describe("what the shell could not do", () => {
  it("says why the clipboard can't be read", () => {
    const { toasts, send } = setup();

    send.failed("Another program is using the clipboard.");

    expect(toasts.items.map((toast) => plain(toast.message))).toEqual(["Bitwire can't read the clipboard: Another program is using the clipboard."]);
  });

  it("says why a notification was refused", () => {
    const { toasts, send } = setup();

    send.refused("Notifications are turned off for Bitwire in System Settings.");

    expect(toasts.items.map((toast) => plain(toast.message))).toEqual(["Bitwire couldn't show a notification: Notifications are turned off for Bitwire in System Settings."]);
  });

  it("stops listening when the window's view goes", () => {
    const { listeners, dispose } = setup();

    dispose();

    expect([listeners.offer.size, listeners.failed.size, listeners.refused.size]).toEqual([0, 0, 0]);
  });
});

describe("what was not added, which the system would not show", () => {
  it("is a toast for each notice, worded as the add dialog worded it", () => {
    const { toasts, send } = setup();

    send.notices(["Skipped report.pdf: a file has this name.", "Skipped b.pdf: a file has this name."]);

    expect(toasts.items.map((toast) => toast.message)).toEqual(["Skipped report.pdf: a file has this name.", "Skipped b.pdf: a file has this name."]);
  });
});
