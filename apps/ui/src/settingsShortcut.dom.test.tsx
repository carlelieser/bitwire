import { fireEvent } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { mountMainWindow } from "./testing/mainWindow";

describe("the settings shortcut", () => {
  it("opens the settings and tells the shell it was the shortcut", async () => {
    const { settingsOpened } = await mountMainWindow();

    // ⌘ on macOS and Ctrl elsewhere: both held, whichever the platform reads.
    fireEvent.keyDown(document.body, { key: ",", metaKey: true, ctrlKey: true });

    expect(settingsOpened).toEqual([[undefined, "shortcut"]]);
  });
});
