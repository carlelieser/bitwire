// QA-DET-01's checks, each with the documentation it is judged by (FEATURES §5 "Detail pane").

import type { CheckSpec } from "../run/recorder.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]): CheckSpec => ({ id, docRefs, expected, severityIfFail });
const PANE = "FEATURES §5 Detail pane";

export const DET = {
  hidden: spec("1.1", [`${PANE}, Position: "Right of the job list; hidden with nothing selected"`], "with no row selected, no detail pane is shown", "S3"),
  header: spec("1.2", [`${PANE}, Position: "Right of the job list"`, `${PANE}, Header: "32 pt file-type icon, name, state line as in the State column, the row action button, and **⋯** opening the job's context menu"`], "a row clicked: the pane shows right of the list, headed by the job's name, a state line, the row action button and ⋯ (More actions)", "S3"),
  width: spec("1.3", [`${PANE}, Width: "360 pt default, resizable 300–560 pt; persists"`], "the pane is 360 px wide on a fresh profile", "S4"),
  tabs: spec("1.4", [`${PANE}, Tabs: "**Overview**, **Sources**, **Connections**, **Integrity**, **Log**, **Request**; ARIA tabs pattern"`, 'TODO "Detail pane": "Sources tab | Source data in the API"'], "ARIA tabs Overview, Connections, Integrity, Log, Request in that order, Overview selected (Sources is not built, so it is judged on its own in 1.5)", "S3"),
  sources: spec("1.5", [`${PANE}, Tabs: "**Sources**"`, 'TODO "Detail pane": "Sources tab | Source data in the API | Unscheduled"'], "a Sources tab", "S3"),
  progress: spec("2.1", [`${PANE}, Overview 2: "**Progress**: 6 pt bar; \\"1.2 GB of 4.7 GB · 26%\\"; speed and ETA; elapsed time."`], "while large.bin downloads: \"{done} of {size} · {n}%\", a speed with time left, and \"Elapsed {time}\"", "S3"),
  segments: spec("2.2", [`${PANE}, Overview 3: "Exposed as \`role=\\"img\\"\` labeled with a summary (\\"1,204 of 1,800 blocks complete, 6 in progress, 2 failed\\")"`, `${PANE}, Accept: "the segment map's accessible label matches the \`SegmentMap\` counts"`], "a role=\"img\" segment map whose label gives the same complete, in-progress and failed counts as the cells it draws", "S3"),
  details: spec("2.3", [`${PANE}, Overview 5: "**Details**: Folder (path, **Reveal**), URL (**Copy**), Queue, Category, Added, Completed, Type (MIME), Resumable (Yes or No, from range support)."`], "rows Folder (with Reveal), URL (with Copy), Queue, Category, Added, Type, Resumable \"Yes\", in that order (Completed comes once it is done; see 5.2)", "S3"),
  copied: spec("2.4", [`${PANE}, Messages: "Copy (URL, checksum, log) | Toast | \\"Copied {what}\\""`], "the URL row's Copy shows the toast \"Copied URL\"", "S4"),
  connections: spec("3.1", [`${PANE}, Connections: "summary line \\"6 of 8 connections · this host allows 8\\"… a count the engine does not report is left out"`, `${PANE}, Connections: "Status is Connecting until the first byte arrives, then Downloading"`], "while downloading: a summary \"{n} of {m} connections\" (with \" · this host allows {k}\" when reported) and a table row per connection, at least one Downloading, each status Connecting, Downloading, Stalled or Retrying", "S3"),
  focus: spec("3.2", [`${PANE}, Focus: "\`Enter\` in the list moves focus into the pane; \`Esc\` returns it to the selected row"`], "real Enter with the row selected puts focus inside the pane; real Esc puts it back on large.bin's row", "S3"),
  integrity: spec("4.1", [`${PANE}, Integrity: "Without checksums: empty state \\"No checksum to verify against. Add one to confirm the file is intact.\\""`, `${PANE}, Integrity: "**Add checksum…** is left out for a \`Complete\` job"`], "the empty-state sentence word for word, and Add checksum… offered while the job is not complete", "S3"),
  log: spec("4.2", [`${PANE}, Log: "time (\`HH:MM:SS\`, with the date when it is not today), level icon (info, warning, error), message"`, `${PANE}, Log kinds: "\`added\` | \\"Added\\"", "\`started\` | \\"Started\\"", "\`downloading\` | \\"Downloading {size}, resumable\\""`], "entries \"Added\", \"Started\" and \"Downloading {size}, resumable\", each with an HH:MM:SS time", "S3"),
  request: spec("4.3", [`${PANE}, Request: "\\"Bitwire's own\\" without a user agent, \\"None\\" without a referrer, header, cookie, or speed limit of its own, \\"Default\\" without the job's own connection limit"`, `${PANE}, Request: "The **Method** row, after the link, shows the method the engine reports (\`GET\` for a download over HTTP)"`, `${PANE}, Request: "**Copy request**… **Edit…** opens the job editor; it is offered for a download that is not finished"`], "Link the fixture URL, then Method GET, User agent \"Bitwire's own\", Referrer, Headers, Cookies and Speed limit \"None\", Connections \"Default\"; Copy request and Edit… offered", "S3"),
  lastTab: spec("5.1", [`${PANE}, Tabs: "the last tab used stays selected across jobs"`], "with Request chosen on large.bin, selecting small.bin keeps Request selected", "S4"),
  completed: spec("5.2", [`${PANE}, Overview 2: "Completed jobs show total time and average speed."`, `${PANE}, Overview 5: "Completed"`, `${PANE}, Connections: "Not active: empty state \\"No open connections. Connections open while the download is active.\\""`, `${PANE}, Log kinds: "\`completed\` | \\"Completed\\""`], "for the completed small.bin: a total time with an average speed, a Completed row, the Connections empty state word for word, and a \"Completed\" log entry", "S3"),
};

/** A Request tab row's documented text, by its label; undefined for a label the docs give no fixed text. */
export function expectedRequestText(label: string, link: string): string | undefined {
  const fixed: Record<string, string> = { Link: link, Method: "GET", "User agent": "Bitwire's own", Referrer: "None", Headers: "None", Cookies: "None", Connections: "Default", "Speed limit": "None" };
  return fixed[label];
}

/** The segment map's label as its cells say it should read (FEATURES §5 Overview 3). */
export function segmentLabelFor(cells: Readonly<Record<string, number>>): string {
  const total = Object.values(cells).reduce((sum, count) => sum + count, 0);
  const format = (count: number) => count.toLocaleString("en-US");
  const parts = [`${format(cells["done"] ?? 0)} of ${format(total)} blocks complete`];
  if (cells["active"]) parts.push(`${format(cells["active"])} in progress`);
  if (cells["failed"]) parts.push(`${format(cells["failed"])} failed`);
  return parts.join(", ");
}
