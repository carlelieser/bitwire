import type { JobAction } from "./actions";
import { message } from "../i18n";
import { viewState } from "./format";
import type { Row } from "./table";

export function rowAction(row: Row): { action: JobAction; label: string } | undefined {
  switch (viewState(row.job.state)) {
    case "downloading":
    case "queued":
    case "waiting":
      return { action: "pause", label: message("jobs-action-pause") };
    case "paused":
      return { action: "resume", label: message("jobs-action-resume") };
    case "failed":
      return { action: "retry", label: message("jobs-action-retry") };
    case "completed":
      return row.job.fileReplaced === true ? undefined : { action: "reveal", label: message("jobs-action-reveal") };
  }
}
