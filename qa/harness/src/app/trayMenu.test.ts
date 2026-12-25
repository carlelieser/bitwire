import { describe, expect, it } from "vitest";
import { rowYs } from "./trayMenu.ts";

describe("tray menu rows on GNOME", () => {
  it("places rows 36 px apart and a separator 19 px more, as measured", () => {
    const ys = rowYs(["No active downloads", null, "Add download…", "Pause all", "Speed limit", "Recent downloads", null, "Open Bitwire"]);
    expect(ys.get("No active downloads")).toBe(62);
    expect(ys.get("Add download…")).toBe(117);
    expect(ys.get("Speed limit")).toBe(189);
    expect(ys.get("Open Bitwire")).toBe(280);
  });

  it("places a submenu's rows from a first y, as Custom… under its separator", () => {
    const ys = rowYs(["Unlimited", "1 MB/s", "5 MB/s", "10 MB/s", null, "Custom…"], 226);
    expect(ys.get("10 MB/s")).toBe(334);
    expect(ys.get("Custom…")).toBe(389);
  });
});
