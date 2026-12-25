/** The palette shows up to this many whole result rows, headings extra (FEATURES §5 "Command palette"). */
export const MAX_ROWS = 8;

/** The list's content height that ends on the last whole row within `limit`, or on the first row when none fits. `bottoms` are the lower edges of the first rows. */
export function wholeRowsBottom(bottoms: readonly number[], limit: number): number {
  const fitting = bottoms.filter((bottom) => bottom <= limit);
  return fitting.length > 0 ? Math.max(...fitting) : (bottoms[0] ?? 0);
}

/** The height of the list that shows as many whole rows as fit, up to `MAX_ROWS`, under the panel's one-third top. */
export function fitList(list: HTMLElement, root: HTMLElement): number {
  const options = [...list.querySelectorAll<HTMLElement>("[role=option]")].slice(0, MAX_ROWS);
  const panelMax = parseFloat(getComputedStyle(root.parentElement ?? root).maxHeight);
  const available = Number.isNaN(panelMax) ? (window.innerHeight * 2) / 3 : panelMax;
  // The root is not capped by the panel's maximum height, so its other parts measure true.
  const chrome = root.offsetHeight - list.offsetHeight;
  const paddingBottom = parseFloat(getComputedStyle(list).paddingBottom) || 0;
  const bottom = wholeRowsBottom(options.map((option) => option.offsetTop + option.offsetHeight), available - chrome - paddingBottom);
  return bottom + paddingBottom;
}

/** Whether rows lie below the list's lower edge; its bottom padding is no row. */
export function hasMoreBelow(list: HTMLElement): boolean {
  const paddingBottom = parseFloat(getComputedStyle(list).paddingBottom) || 0;
  return list.scrollTop + list.clientHeight < list.scrollHeight - paddingBottom - 1;
}
