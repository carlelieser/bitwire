/** A sheet or dialog already holds the window; window-wide shortcuts wait for it to close. */
export const isDialogShowing = () => document.querySelector('[role="dialog"], [role="alertdialog"]') !== null;
