// Where a sheet puts focus when it opens (DESIGN §2).

/**
 * Focuses the field marked `autofocus`, else leaves the dialog to focus the
 * first one: the dialog's own focus on opening would pass over the mark.
 */
export function focusMarked(event: Event) {
  const marked = (event.currentTarget as HTMLElement).querySelector<HTMLElement>("[autofocus]");
  if (marked !== null) {
    event.preventDefault();
    // Later, as the dialog's own focus would be, so a closing menu's return
    // of focus to its button comes first.
    setTimeout(() => marked.focus(), 0);
  }
}
