// What a person typed as a checksum, judged as the engine's `Checksum::from_text`
// does (crates/bw-core/src/checksum.rs): `algorithm:hex`, or bare hex whose
// length names the algorithm.

import { algorithmLabel, digestBytes, normalizeAlgorithm } from "./algorithm";

export type ChecksumText =
  | { kind: "none" }
  | { kind: "recognized"; label: string }
  | { kind: "malformed" };

/** Characters Rust's `str::trim` removes; JavaScript's differs at U+0085 and U+FEFF. */
const EDGE = /^[\t-\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+|[\t-\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+$/g;

/** Hex digits of bare checksums, by digest length: 32 MD5, 40 SHA-1, 64 SHA-256, 128 SHA-512. BLAKE3 needs its prefix. */
const BARE: Readonly<Record<number, string>> = { 32: "md5", 40: "sha1", 64: "sha256", 128: "sha512" };

export function trimEdge(text: string): string {
  return text.replace(EDGE, "");
}

/** Letters, digits, and dashes, with at least one letter: `sha-256`, `xxh3`. */
function isAlgorithmName(name: string): boolean {
  return /^[A-Za-z0-9-]+$/.test(name) && /[A-Za-z]/.test(name);
}

function isDigest(hex: string, algorithm: string): boolean {
  const isHex = hex.length > 0 && hex.length % 2 === 0 && /^[0-9A-Fa-f]+$/.test(hex);
  const bytes = digestBytes(algorithm);
  return isHex && (bytes === undefined || hex.length === bytes * 2);
}

/** The algorithm and digest of the text, as typed; none when no algorithm can be told. */
function split(text: string): { name: string; algorithm: string; hex: string } | undefined {
  const colon = text.indexOf(":");
  if (colon < 0) {
    const algorithm = BARE[text.length];
    return algorithm === undefined ? undefined : { name: algorithm, algorithm, hex: text };
  }
  const name = text.slice(0, colon);
  return isAlgorithmName(name) ? { name, algorithm: normalizeAlgorithm(name), hex: trimEdge(text.slice(colon + 1)) } : undefined;
}

/** A checksum text the engine accepts. */
export interface ParsedChecksum {
  /** Lowercase, as the engine names it; see `normalizeAlgorithm`. */
  algorithm: string;
  /** The algorithm as typed, which a plugin's name is shown as. */
  name: string;
  /** Lowercase hex. */
  expected: string;
}

/** The checksum a text names; none when the engine would refuse it. */
export function parseChecksum(typed: string): ParsedChecksum | undefined {
  const found = split(trimEdge(typed));
  if (found === undefined || !isDigest(found.hex, found.algorithm)) {
    return undefined;
  }
  return { algorithm: found.algorithm, name: found.name, expected: found.hex.toLowerCase() };
}

/** A bare digest as long as SHA-256's may be BLAKE3, which only its prefix tells apart. */
export const BARE_SHA256_LABEL = "SHA-256 (for BLAKE3, write blake3: before it)";

function label(parsed: ParsedChecksum, isBare: boolean): string {
  if (digestBytes(parsed.algorithm) === undefined) {
    return parsed.name;
  }
  return isBare && parsed.algorithm === "sha256" ? BARE_SHA256_LABEL : algorithmLabel(parsed.algorithm);
}

/** Blank is no checksum; anything else is recognized, with the algorithm's name, or malformed. */
export function readChecksum(typed: string): ChecksumText {
  const text = trimEdge(typed);
  if (text === "") {
    return { kind: "none" };
  }
  const parsed = parseChecksum(text);
  if (parsed === undefined) {
    return { kind: "malformed" };
  }
  return { kind: "recognized", label: label(parsed, !text.includes(":")) };
}

export const MALFORMED_TEXT = "Not a recognized checksum (MD5, SHA-1, SHA-256, SHA-512, BLAKE3).";
