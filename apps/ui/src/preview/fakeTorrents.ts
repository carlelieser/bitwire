// The torrent gate as the engine keeps it (A-89, FEATURES F-2.10): until the
// store contract lands, `job.add` refuses a call holding a magnet link or a
// local `.torrent` file as a whole, naming each such input, and adds nothing.

import { isTorrentInput } from "../add/model";
import type { AddInput, ErrorData } from "../engine/rpc.gen";
import { refused } from "./refusals";

const inputOf = (input: AddInput): string => (typeof input === "string" ? input : input.input);

/** Refuses `inputs` when any is a torrent's, with `torrents_unavailable` and the rising indexes of each. */
export function checkTorrents(inputs: readonly AddInput[]): void {
  const torrents = inputs.flatMap((input, index) => (isTorrentInput(inputOf(input)) ? [index] : []));
  if (torrents.length > 0) {
    const data: ErrorData = { kind: "invalid_input", detail: "torrents_unavailable", inputs: torrents };
    throw refused(data, "torrents are not available in this build");
  }
}
