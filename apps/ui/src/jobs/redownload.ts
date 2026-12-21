// Re-download asks first: the bytes already downloaded are discarded
// (FEATURES §5.1 "Confirmation dialogs").

import { formatSize, type SizeBase } from "./format";
import type { Row } from "./table";

export interface RedownloadDialog {
  title: string;
  body: string;
  keep: string;
  confirm: string;
}

export function redownloadDialog(rows: readonly Row[], base: SizeBase): RedownloadDialog {
  const received = rows.reduce((sum, row) => sum + row.job.completedBytes, 0);
  const what = rows.length === 1 ? (rows[0] as Row).job.name : `${rows.length} downloads`;
  return {
    title: `Download ${what} again?`,
    body: `The ${formatSize(received, base)} already downloaded will be discarded.`,
    keep: "Keep",
    confirm: "Download again",
  };
}
