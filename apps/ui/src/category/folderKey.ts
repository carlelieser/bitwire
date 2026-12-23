// How the engine tells two categories' default folders apart
// (crates/bw-app/src/settings/categories.rs): by the folder's name, folded as
// the strictest `NameFolding` folds it (crates/bw-core/src/path.rs), which
// joins every pair NTFS or APFS holds as one name.

import { sanitizeName } from "./filename";

/** `point`'s upper case when that is one code point, else itself, as NTFS upper-cases each character alone. */
function upperAlone(point: string): string {
  const upper = point.toUpperCase();
  return [...upper].length === 1 ? upper : point;
}

/** `point` case folded: lowered, raised, and lowered, which gives full folds such as `ẞ` to `ss`. */
const folded = (point: string) => point.toLowerCase().toUpperCase().toLowerCase();

/** The name two categories may not share: their folders' names, decomposed, each character upper-cased alone and folded, composed again. */
export function folderKey(name: string): string {
  const decomposed = [...sanitizeName(name).normalize("NFD")];
  return decomposed.map((point) => folded(upperAlone(point))).join("").normalize("NFC");
}
