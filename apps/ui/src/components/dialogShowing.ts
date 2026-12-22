/** A sheet or dialog already holds the window; window-wide shortcuts wait for it to close. A popover holds nothing, though its content has the dialog role. */
export const isDialogShowing = () => document.querySelector('[role="dialog"]:not(.bw-popover), [role="alertdialog"]') !== null;
