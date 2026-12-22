import { describe, expect, it, vi } from "vitest";

import { onWindowShown } from "./windowShown";

function become(state: DocumentVisibilityState) {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(state);
  document.dispatchEvent(new Event("visibilitychange"));
}

describe("onWindowShown", () => {
  it("tells each time the window becomes visible, and not when it is hidden", () => {
    const heard = vi.fn();
    const stop = onWindowShown(heard);

    become("hidden");
    expect(heard).not.toHaveBeenCalled();
    become("visible");
    become("hidden");
    become("visible");
    expect(heard).toHaveBeenCalledTimes(2);

    stop();
    become("visible");
    expect(heard).toHaveBeenCalledTimes(2);
  });
});
