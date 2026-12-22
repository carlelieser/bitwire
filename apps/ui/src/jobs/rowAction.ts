// The row's action button, apart from the row that draws it.

import type { JobAction } from "./actions";
import { viewState } from "./format";
import type { Row } from "./table";

/** The row's one action button (FEATURES §5 "Row action button"). */
export function rowAction(row: Row): { action: JobAction; label: string } | undefined {
  switch (viewState(row.job.state)) {
    case "downloading":
    case "queued":
    case "waiting":
      return { action: "pause", label: "Pause" };
    case "paused":
      return { action: "resume", label: "Resume" };
    case "failed":
      return { action: "retry", label: "Retry" };
    case "completed":
      return row.job.fileReplaced === true ? undefined : { action: "reveal", label: "Reveal" };
  }
}
