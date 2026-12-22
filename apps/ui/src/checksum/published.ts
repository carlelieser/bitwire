// A checksum `job.probe` found published next to a URL (FEATURES F-4.1,
// "Sidecar files"), as the add dialog offers it.

import type { PublishedChecksum } from "../engine/rpc.gen";
import { algorithmLabel } from "./algorithm";
import { parseChecksum } from "./text";

/** The sidecar file's name, as its URL's last path segment. */
export function sidecarName(published: PublishedChecksum): string {
  const segment = URL.parse(published.url)?.pathname.split("/").filter((part) => part.length > 0).pop();
  return segment === undefined ? published.url : decodeURIComponent(segment);
}

/** "SHA-256 from tool.zip.sha256". */
export function publishedLabel(published: PublishedChecksum): string {
  const algorithm = parseChecksum(published.checksum)?.algorithm;
  const name = algorithm === undefined ? "Checksum" : algorithmLabel(algorithm);
  return `${name} from ${sidecarName(published)}`;
}
