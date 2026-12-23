// A plugin's job metadata as a panel row or column shows it (PLUGINS §7.2
// `format`). Metadata is text on the wire; one that does not read as its
// format shows as text.

import { formatAbsolute, formatEta, formatSize, type SizeBase } from "../jobs/format";
import type { Format } from "./schema";
import { shownText } from "./text";

function asNumber(value: string): number | undefined {
  const parsed = Number(value.trim());
  return value.trim() === "" || !Number.isFinite(parsed) ? undefined : parsed;
}

/** `datetime` is Unix seconds, `duration` seconds, `bytes` a count of bytes. */
export function formatMeta(value: string, format: Format, sizeBase: SizeBase): string {
  const number = asNumber(value);
  if (number === undefined || format === "text" || format === "url") {
    return shownText(value, "value");
  }
  switch (format) {
    case "bytes":
      return formatSize(number, sizeBase);
    case "number":
      return number.toLocaleString();
    case "datetime":
      return formatAbsolute(number);
    case "duration":
      return formatEta(number);
  }
}
