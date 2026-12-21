// What each notification says (FEATURES F-1.2, §5 "Job list" and "Add dialog").

import type { JobView } from "../engine/rpc.gen";
import type { CopiedLink } from "../clipboard/links";
import { stateText } from "../jobs/format";
import type { Effect, NotificationContent } from "./types";

const REPORT: Effect = { kind: "report" };

export function finished(job: JobView): NotificationContent {
  return {
    title: `${job.name} finished`,
    body: "",
    actions: [
      { id: "open", label: "Open", effect: { kind: "openJob", id: job.id } },
      { id: "reveal", label: "Reveal", effect: { kind: "revealJob", id: job.id } },
    ],
    effect: { kind: "showJobs", ids: [job.id] },
  };
}

export function failed(job: JobView): NotificationContent {
  const show: Effect = { kind: "showJobs", ids: [job.id] };
  return {
    title: `${job.name} failed`,
    body: stateText(job).label,
    actions: [{ id: "show", label: "Show", effect: show }],
    effect: show,
  };
}

export function added(jobs: readonly JobView[]): NotificationContent {
  const show: Effect = { kind: "showJobs", ids: jobs.map((job) => job.id) };
  const [only] = jobs;
  return {
    title: jobs.length === 1 && only !== undefined ? `Added ${only.name}` : `Added ${jobs.length} downloads`,
    body: "",
    actions: [{ id: "show", label: "Show", effect: show }],
    effect: show,
  };
}

/** "Download {filename}?" over the host; several links count themselves and list their hosts. */
export function copiedLinks(links: readonly CopiedLink[]): NotificationContent {
  const [first] = links;
  const hosts = [...new Set(links.map((link) => link.host))].join(", ");
  return {
    title: links.length === 1 && first !== undefined ? `Download ${first.filename}?` : `Download ${links.length} links?`,
    body: hosts,
    actions: [{ id: "download", label: "Download", effect: REPORT }],
    effect: REPORT,
  };
}

/** The toast for a focused window. */
export function copiedLinksToast(links: readonly CopiedLink[]): string {
  const [first] = links;
  return links.length === 1 && first !== undefined ? `Copied link: ${first.filename} · ${first.host}` : `Copied ${links.length} links`;
}
