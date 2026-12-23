// How much the job list reads and holds at a time (FEATURES §5 "Reading the
// list"). The window takes them as a dependency, so a test can make them
// small and reach deep pages of the order with few jobs.

export interface ListSizes {
  /** Rows the first read brings with the order's start: a screen and its margin, so the list shows after one answer. */
  firstRows: number;
  /** Ids one read of the order pages, and the most one read names (`job.list` `limit` and `ids`). */
  page: number;
  /** Ids read past the last row in view, so scrolling seldom waits. */
  lookahead: number;
  /** Rows read on each side of those in view. */
  margin: number;
  /** The most rows held; past it, rows far from view are let go. */
  maxRows: number;
  /** How far into the order a list built again looks for the job it was on. */
  anchorSearch: number;
}

export const LIST_SIZES: ListSizes = { firstRows: 100, page: 1_000, lookahead: 200, margin: 50, maxRows: 2_000, anchorSearch: 5_000 };
