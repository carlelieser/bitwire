//! How much of checksums a job keeps (ARCHITECTURE §9.2): how long a
//! digest and an algorithm's name may be, and how many checksums a job
//! holds as sources add theirs.

use super::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope};

/// The longest digest a checksum may expect, a verifier plugin's too:
/// SHA-512's, so a job's checksums stay a small part of its view.
pub const MAX_DIGEST_BYTES: usize = 64;
/// The longest algorithm name, a verifier plugin's too.
pub const MAX_ALGORITHM_NAME_BYTES: usize = 32;
/// The longest checksum as people write one: a name, a colon, and the hex.
pub const MAX_CHECKSUM_TEXT_BYTES: usize = MAX_ALGORITHM_NAME_BYTES + 1 + 2 * MAX_DIGEST_BYTES;
/// The most checksums a job keeps; past it, those it had come first and
/// later ones found are dropped.
pub const MAX_CHECKSUMS: usize = 16;

/// Whether a digest of `digest_len` bytes can be one `algorithm` gives
/// and both are within their bounds: a built-in algorithm's own length, or
/// up to [`MAX_DIGEST_BYTES`] for another; a name of 1 to
/// [`MAX_ALGORITHM_NAME_BYTES`] bytes.
pub fn fits(algorithm: &Algorithm, digest_len: usize) -> bool {
    let is_named = (1..=MAX_ALGORITHM_NAME_BYTES).contains(&algorithm.name().len());
    let is_sized = match algorithm.digest_len() {
        Some(expected) => digest_len == expected,
        None => (1..=MAX_DIGEST_BYTES).contains(&digest_len),
    };
    is_named && is_sized
}

/// Whether two checksums expect the same digest of the same bytes.
fn is_same(old: &Checksum, new: &Checksum) -> bool {
    let covered = |checksum: &Checksum| (checksum.scope.clone(), checksum.resource);
    (&old.algorithm, &old.expected) == (&new.algorithm, &new.expected) && covered(old) == covered(new)
}

/// `existing` with the whole-file checksums of `origin` replaced by those
/// just `found` there. One found again unchanged keeps what verifying it
/// found; piece checksums, which no probe finds, stay.
pub fn with_found(existing: &[Checksum], found: &[Checksum], origin: ChecksumOrigin) -> Vec<Checksum> {
    let kept = existing
        .iter()
        .filter(|checksum| checksum.origin != origin || checksum.scope != ChecksumScope::WholeFile)
        .cloned();
    let fresh = found.iter().map(|new| {
        let earlier = existing
            .iter()
            .find(|old| old.origin == origin && is_same(old, new));
        earlier.unwrap_or(new).clone()
    });
    capped(kept.chain(fresh))
}

/// `existing` with those `found` that it lacks added: after a mismatch the
/// checksums the file failed stay, whatever the source says next.
pub fn with_added(existing: &[Checksum], found: &[Checksum]) -> Vec<Checksum> {
    let fresh = found
        .iter()
        .filter(|new| !existing.iter().any(|old| is_same(old, new)));
    capped(existing.iter().chain(fresh).cloned())
}

/// `existing` with `pieces`, each replacing one of the same range and
/// algorithm. Pieces are kept only as the evidence of why a job stopped
/// checking a server's content digests, so they never crowd out a
/// whole-file checksum: past [`MAX_CHECKSUMS`] the newest are dropped.
pub fn with_pieces(existing: &[Checksum], pieces: Vec<Checksum>) -> Vec<Checksum> {
    let is_replaced = |checksum: &Checksum| {
        let is_piece = matches!(checksum.scope, ChecksumScope::Range(_));
        is_piece
            && pieces
                .iter()
                .any(|piece| piece.scope == checksum.scope && piece.algorithm == checksum.algorithm)
    };
    let kept: Vec<Checksum> = existing
        .iter()
        .filter(|checksum| !is_replaced(checksum))
        .cloned()
        .collect();
    capped(kept.into_iter().chain(pieces))
}

/// The first [`MAX_CHECKSUMS`] of `checksums`, whole-file ones before
/// pieces, each kind in its order: range checking reads only whole-file
/// ones, so pieces only fill what those leave.
fn capped(checksums: impl Iterator<Item = Checksum>) -> Vec<Checksum> {
    let (whole, pieces): (Vec<_>, Vec<_>) =
        checksums.partition(|checksum| checksum.scope == ChecksumScope::WholeFile);
    whole.into_iter().chain(pieces).take(MAX_CHECKSUMS).collect()
}
