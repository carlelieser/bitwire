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
pub const CUT: &str = "cut";

/// A save drops a known key the record no longer sets, so a key written but
/// missing here could never be cleared.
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
