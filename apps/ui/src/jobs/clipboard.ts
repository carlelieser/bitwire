// What Copy URL puts on the clipboard (FEATURES §5 "Context menu").

import type { JobView } from "../engine/rpc.gen";

export interface UrlCopy {
  /** One URL per line, in the order the jobs are given. */
  text: string;
  /** For the toast: "URL" or "3 URLs". */
  what: string;
}

export function urlCopy(jobs: readonly JobView[]): UrlCopy {
  return { text: jobs.map((job) => job.input).join("\n"), what: jobs.length === 1 ? "URL" : `${jobs.length} URLs` };
}
