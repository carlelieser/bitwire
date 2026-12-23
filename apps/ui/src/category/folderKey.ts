// How the engine tells two categories' default folders apart
// (crates/bw-app/src/settings/categories.rs): by the folder's name.

import { sanitizeName } from "./filename";

/** The name two categories may not share: how their folders are named, compared in NFC and ignoring case. */
export function folderKey(name: string): string {
  return sanitizeName(name).toUpperCase().toLowerCase().normalize("NFC");
}
