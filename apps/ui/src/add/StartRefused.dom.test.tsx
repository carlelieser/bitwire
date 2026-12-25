import { beforeEach, describe, expect, it } from "vitest";

import { toasts } from "../components/toasts";
import { mountMainWindowRefusing } from "../testing/mainWindow";

beforeEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

describe("the main window after a start given files on another host", () => {
  it("tells about each file by its own name, and opens no add dialog", async () => {
    await mountMainWindowRefusing(["links.txt", "notes.iso"]);

    expect(toasts.items.map((toast) => toast.message)).toEqual(
      ["links.txt", "notes.iso"].map((name) => `\u2068${name}\u2069 is on a network location, so Bitwire didn't open it. Copy it to this computer, then open it.`),
    );
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });
});
