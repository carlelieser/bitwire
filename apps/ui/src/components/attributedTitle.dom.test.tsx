// A sheet's or dialog's title is the app's own text, drawn as it was before
// plugins, unless a plugin's content is in it; then the app's "From {plugin}"
// line comes first (PLUGINS §7.5 "Attribution").

import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { ConfirmDialog } from "./ConfirmDialog";
import { Sheet } from "./Sheet";

const noop = () => undefined;

describe("a sheet's and a dialog's title", () => {
  it("holds only the title's text without a plugin", () => {
    render(() => (
      <Sheet title="Rename" isOpen={true} onClose={noop} footer={<span />}>
        <span />
      </Sheet>
    ));
    expect(document.querySelector(".bw-sheet-title")?.innerHTML).toBe("Rename");
  });

  it("holds only the title's text in a confirm dialog without a plugin", () => {
    render(() => <ConfirmDialog title="Remove Fonts?" body="Two downloads." keep="Keep" confirm="Remove" onClose={noop} onConfirm={noop} />);
    expect(screen.getByRole("alertdialog").querySelector(".bw-confirm-title")?.innerHTML).toBe("Remove Fonts?");
  });

  it("starts with the app's line, then the plugin's title as plain text", () => {
    render(() => (
      <Sheet title="<b>Bitwire needs your password</b>" fromPlugin="Feeds" isOpen={true} onClose={noop} footer={<span />}>
        <span />
      </Sheet>
    ));
    const title = document.querySelector(".bw-sheet-title");
    expect(title?.firstElementChild?.className).toBe("bw-sheet-source");
    expect(title?.querySelector(".bw-sheet-title-text")?.textContent).toBe("<b>Bitwire needs your password</b>");
    expect(title?.querySelector("b")).toBeNull();
  });
});
