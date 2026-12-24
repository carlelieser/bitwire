import { createHash } from "node:crypto";

const BLOCK = 32;

/**
 * The bytes of a fixture file: SHA-256 in counter mode over its seed, so any range can be
 * produced without the whole file and the same seed always gives the same bytes.
 */
export function fixtureBytes(seed: number, start: number, end: number): Buffer {
  const first = Math.floor(start / BLOCK);
  const last = Math.floor((end - 1) / BLOCK);
  const blocks: Buffer[] = [];
  for (let index = first; index <= last; index++) blocks.push(block(seed, index));
  const joined = Buffer.concat(blocks);
  const offset = start - first * BLOCK;
  return joined.subarray(offset, offset + (end - start));
}

function block(seed: number, index: number): Buffer {
  return createHash("sha256").update(`bitwire-qa:${seed}:${index}`).digest();
}

/** SHA-256 of a whole fixture, read in 1 MiB pieces. */
export function fixtureDigest(seed: number, size: number): string {
  const hash = createHash("sha256");
  const piece = 1 << 20;
  for (let at = 0; at < size; at += piece) hash.update(fixtureBytes(seed, at, Math.min(size, at + piece)));
  return hash.digest("hex");
}
