use std::path::PathBuf;

use super::{
    JobConflict, JobContent, JobErrors, JobLimits, JobPlacement, JobRecord, JobRetention, JobScheduling,
    JobSource, JobStatus, JobTorrent,
};
use crate::ids::{JobId, QueueId};
use crate::job::State;
use crate::locator::Locator;
use crate::path::ConflictPolicy;
use crate::time::Timestamp;
use crate::torrent::{SeedLimit, SwarmOptions};

impl JobRecord {
    pub fn queued(id: JobId, queue: QueueId, input: Locator) -> Self {
        Self {
            id,
            queue,
            source: JobSource {
                input,
                name: String::new(),
                context_revision: 0,
            },
            status: JobStatus {
                state: State::Queued,
                created_at: Timestamp(0),
                started_at: None,
                completed_at: None,
                elapsed_seconds: 0,
            },
            scheduling: JobScheduling {
                retry_at: None,
                position: 0,
            },
            retention: JobRetention {
                completion: None,
                ages_from: None,
                ageing_at: None,
            },
            errors: JobErrors {
                failure: None,
                disk_full: None,
            },
            content: JobContent {
                total_bytes: None,
                completed_bytes: 0,
                mime: None,
                has_ranges: None,
                checksums: Vec::new(),
                mismatch_restarts: 0,
                ignores_content_digest: false,
                has_seen_content_digest: false,
            },
            placement: JobPlacement {
                directory: None,
                category: String::new(),
                is_category_chosen: false,
                is_folder_by_category: false,
                folder_kept: None,
                is_file_replaced: false,
                is_private_download: false,
                conflict: JobConflict {
                    policy: ConflictPolicy::Rename,
                    unknown: None,
                },
            },
            limits: JobLimits {
                max_connections: None,
                download_limit: None,
            },
            torrent: JobTorrent {
                seeding: None,
                swarm: SwarmOptions {
                    seed_ratio: SeedLimit::Default,
                    seed_time: SeedLimit::Default,
                    upload_limit: None,
                    is_sequential: false,
                },
            },
        }
    }
}

impl JobSource {
    pub fn default() -> Self {
        Self {
            input: Locator::File(PathBuf::new()),
            name: String::new(),
            context_revision: 0,
        }
    }
}

impl JobStatus {
    pub fn default() -> Self {
        Self {
            state: State::Queued,
            created_at: Timestamp(0),
            started_at: None,
            completed_at: None,
            elapsed_seconds: 0,
        }
    }
}

impl JobScheduling {
    pub fn default() -> Self {
        Self {
            retry_at: None,
            position: 0,
        }
    }
}

impl JobRetention {
    pub fn default() -> Self {
        Self {
            completion: None,
            ages_from: None,
            ageing_at: None,
        }
    }
}

impl JobErrors {
    pub fn default() -> Self {
        Self {
            failure: None,
            disk_full: None,
        }
    }
}

impl JobContent {
    pub fn default() -> Self {
        Self {
            total_bytes: None,
            completed_bytes: 0,
            mime: None,
            has_ranges: None,
            checksums: Vec::new(),
            mismatch_restarts: 0,
            ignores_content_digest: false,
            has_seen_content_digest: false,
        }
    }
}

impl JobPlacement {
    pub fn default() -> Self {
        Self {
            directory: None,
            category: String::new(),
            is_category_chosen: false,
            is_folder_by_category: false,
            folder_kept: None,
            is_file_replaced: false,
            is_private_download: false,
            conflict: JobConflict {
                policy: ConflictPolicy::Rename,
                unknown: None,
            },
        }
    }
}

impl JobLimits {
    pub fn default() -> Self {
        Self {
            max_connections: None,
            download_limit: None,
        }
    }
}

impl JobTorrent {
    pub fn default() -> Self {
        Self {
            seeding: None,
            swarm: SwarmOptions {
                seed_ratio: SeedLimit::Default,
                seed_time: SeedLimit::Default,
                upload_limit: None,
                is_sequential: false,
            },
        }
    }
}
