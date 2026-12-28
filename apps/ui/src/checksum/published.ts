// A checksum `job.probe` found published next to a URL (FEATURES F-4.1,
// "Sidecar files"), as the add dialog offers it.

import type { PublishedChecksum } from "../engine/rpc.gen";
import { message } from "../i18n";
import { algorithmLabel } from "./algorithm";
import { parseChecksum } from "./text";

export function sidecarName(published: PublishedChecksum): string {
  const segment = URL.parse(published.url)?.pathname.split("/").filter((part) => part.length > 0).pop();
  return segment === undefined ? published.url : decodeURIComponent(segment);
}

export function publishedLabel(published: PublishedChecksum): string {
  const algorithm = parseChecksum(published.checksum)?.algorithm;
  const name = algorithm === undefined ? message("checksum-label") : algorithmLabel(algorithm);
  return message("checksum-published", { name, file: sidecarName(published) });
}
