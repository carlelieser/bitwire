// Checksum algorithms as people read them (FEATURES F-4.1).

/** Digest lengths in bytes of the algorithms the engine hashes itself. */
const DIGEST_BYTES: Readonly<Record<string, number>> = { md5: 16, sha1: 20, sha256: 32, sha512: 64, blake3: 32 };

const LABELS: Readonly<Record<string, string>> = { md5: "MD5", sha1: "SHA-1", sha256: "SHA-256", sha512: "SHA-512", blake3: "BLAKE3" };

/** Lowercase without dashes, as the engine names algorithms: `SHA-256` is `sha256`. */
export function normalizeAlgorithm(name: string): string {
  return name.replaceAll("-", "").toLowerCase();
}

/** The digest length in bytes of a built-in algorithm; none for a plugin's. */
export function digestBytes(algorithm: string): number | undefined {
  return DIGEST_BYTES[algorithm];
}

/** "SHA-256" for a built-in algorithm; a plugin's name as it is. */
export function algorithmLabel(algorithm: string): string {
  return LABELS[algorithm] ?? algorithm;
}
