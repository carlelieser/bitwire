//! The keys of a job's options JSON this version writes and reads.

pub const DIRECTORY: &str = "directory";
pub const MAX_CONNECTIONS: &str = "maxConnections";
pub const DOWNLOAD_LIMIT: &str = "downloadLimit";
pub const CONFLICT: &str = "conflict";
pub const FILE_REPLACED: &str = "fileReplaced";
pub const SEED_RATIO: &str = "seedRatio";
pub const SEED_TIME: &str = "seedTime";
pub const UPLOAD_LIMIT: &str = "uploadLimit";
pub const SEQUENTIAL: &str = "sequential";
pub const SEEDING: &str = "seeding";
pub const FOLDER_KEPT: &str = "folderKept";
/// The job's texts cut to their bounds as they were stored.
pub const CUT: &str = "cut";

/// Every key above: a save drops one the record no longer sets and keeps
/// any other key, so a key written but missing here could never be cleared.
pub const KNOWN: [&str; 12] = [
    DIRECTORY,
    MAX_CONNECTIONS,
    DOWNLOAD_LIMIT,
    CONFLICT,
    FILE_REPLACED,
    SEED_RATIO,
    SEED_TIME,
    UPLOAD_LIMIT,
    SEQUENTIAL,
    SEEDING,
    FOLDER_KEPT,
    CUT,
];
