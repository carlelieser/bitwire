use super::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope};

/// SHA-512's, so a job's checksums stay a small part of its view.
pub const MAX_DIGEST_BYTES: usize = 64;
pub const MAX_ALGORITHM_NAME_BYTES: usize = 32;
pub const MAX_CHECKSUM_TEXT_BYTES: usize = MAX_ALGORITHM_NAME_BYTES + 1 + 2 * MAX_DIGEST_BYTES;
pub const MAX_CHECKSUMS: usize = 16;

pub fn fits(algorithm: &Algorithm, digest_len: usize) -> bool {
    let is_named = (1..=MAX_ALGORITHM_NAME_BYTES).contains(&algorithm.name().len());
    let is_sized = match algorithm.digest_len() {
        Some(expected) => digest_len == expected,
        None => (1..=MAX_DIGEST_BYTES).contains(&digest_len),
    };
    is_named && is_sized
}

fn is_same(old: &Checksum, new: &Checksum) -> bool {
    let covered = |checksum: &Checksum| (checksum.scope.clone(), checksum.resource);
    (&old.algorithm, &old.expected) == (&new.algorithm, &new.expected) && covered(old) == covered(new)
}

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

pub fn with_added(existing: &[Checksum], found: &[Checksum]) -> Vec<Checksum> {
    let fresh = found
        .iter()
        .filter(|new| !existing.iter().any(|old| is_same(old, new)));
    capped(existing.iter().chain(fresh).cloned())
}

/// Pieces only explain why a job stopped checking a server's digests, so they
/// never crowd out a whole-file checksum.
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

fn capped(checksums: impl Iterator<Item = Checksum>) -> Vec<Checksum> {
    let (whole, pieces): (Vec<_>, Vec<_>) =
        checksums.partition(|checksum| checksum.scope == ChecksumScope::WholeFile);
    whole.into_iter().chain(pieces).take(MAX_CHECKSUMS).collect()
}
