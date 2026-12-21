// What Copy URL puts on the clipboard (FEATURES §5 "Context menu").

import type { Row } from "./table";

export interface UrlCopy {
  /** One URL per line, in the order the rows are given. */
  text: string;
  /** For the toast: "URL" or "3 URLs". */
  what: string;
}

export function urlCopy(rows: readonly Row[]): UrlCopy {
  return { text: rows.map((row) => row.job.input).join("\n"), what: rows.length === 1 ? "URL" : `${rows.length} URLs` };
}
