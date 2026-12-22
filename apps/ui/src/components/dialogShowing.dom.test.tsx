import { render } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { isDialogShowing } from "./dialogShowing";

describe("isDialogShowing", () => {
  it("is true while a dialog or an alert dialog is in the document", () => {
    expect(isDialogShowing()).toBe(false);
    const dialog = render(() => <div role="dialog" />);
    expect(isDialogShowing()).toBe(true);
    dialog.unmount();
    const alert = render(() => <div role="alertdialog" />);
    expect(isDialogShowing()).toBe(true);
    alert.unmount();
    expect(isDialogShowing()).toBe(false);
  });
});
