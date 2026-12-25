//! The damage each stored value can take, and the read that meets it.

pub const SENTINEL: &str = "S3NT1NEL";

/// Which read meets the damaged value.
#[derive(Clone, Copy, Debug)]
pub enum Read {
    Job,
    JobsByIds,
    LastResponse,
    Log,
    Resources,
    HostProfile,
    Queues,
    RemovalWork,
    Jobs,
    Counts,
    History,
    JobIds,
    JobIdsByState,
    Plugins,
    Torrent,
    TorrentProgress,
    HeldKeys,
}

/// An add key a damaged row holds, so the read selects it.
pub const KEY: &str = "0123456789abcdef0123456789abcdef";

/// A plugin row whose columns are whole, for a case to damage one.
macro_rules! plugin {
    ($id:literal, $disabled:literal, $grants:literal) => {
        concat!(
            "INSERT INTO plugins (id, version, manifest, digest, package, is_verified, disabled, grants, settings, installed_at, updated_at) VALUES (",
            $id, ", '1', '{}', 'd', x'00', 1, ", $disabled, ", ", $grants, ", '{}', 1, 1)"
        )
    };
}

/// A torrent's removal, whose file rows a read then decodes; the damage
/// that follows it is a second statement.
macro_rules! torrent_removal {
    () => {
        "INSERT INTO removal_work (job_id, kind, path) VALUES ('{job}', 'torrent', '/x');\n"
    };
}

/// Each stored value a read decodes: the damage, as SQL taking the bad
/// value as `?1` (`{job}` is the job's id; statements end in `;` and a line
/// break), what reads it, and the column the error names.
pub const CASES: &[(&str, Read, &str)] = &[
    ("UPDATE jobs SET state = ?1", Read::Job, "jobs.state"),
    ("UPDATE jobs SET input = ?1", Read::Job, "jobs.input"),
    ("UPDATE jobs SET options = ?1", Read::Job, "jobs.options"),
    (
        // The failure's other columns are read only with its message.
        "UPDATE jobs SET error_message = 'reset', error_detail = ?1",
        Read::Job,
        "jobs.error_detail",
    ),
    (
        "UPDATE jobs SET error_message = 'reset', error_challenge = ?1",
        Read::Job,
        "jobs.error_challenge",
    ),
    (
        "UPDATE jobs SET error_message = 'reset', retry_error_kind = ?1",
        Read::Job,
        "jobs.retry_error_kind",
    ),
    (
        "INSERT INTO checksums (job_id, position, algorithm, expected, scope, origin) VALUES ('{job}', 0, 'sha256', x'00', ?1, 'user')",
        Read::JobsByIds,
        "checksums.scope",
    ),
    (
        "INSERT INTO checksums (job_id, position, algorithm, expected, scope, origin) VALUES ('{job}', 0, 'sha256', x'00', 'whole', ?1)",
        Read::JobsByIds,
        "checksums.origin",
    ),
    (
        "UPDATE job_responses SET response = ?1",
        Read::LastResponse,
        "job_responses.response",
    ),
    (
        "INSERT INTO events (at, kind, job_id, data) VALUES (1, 'added', '{job}', ?1)",
        Read::Log,
        "events.data",
    ),
    (
        "INSERT INTO resources (id, job_id, name, validator) VALUES ('{job}', '{job}', 'a', ?1)",
        Read::Resources,
        "resources.validator",
    ),
    (
        "INSERT INTO host_profiles (host, profile, updated_at) VALUES ('example.com', ?1, 1)",
        Read::HostProfile,
        "host_profiles.profile",
    ),
    ("UPDATE queues SET policy = ?1", Read::Queues, "queues.policy"),
    (
        "INSERT INTO removal_work (job_id, kind, path) VALUES ('{job}', ?1, '/x')",
        Read::RemovalWork,
        "removal_work.kind",
    ),
    (
        "INSERT INTO removal_work (job_id, kind, path) VALUES (?1, 'trash', '/x')",
        Read::RemovalWork,
        "removal_work.job_id",
    ),
    (
        concat!(
            torrent_removal!(),
            "INSERT INTO removal_work_files (job_id, ordinal, path, action, state) VALUES ('{job}', 0, x'753a2f78', ?1, 'pending')"
        ),
        Read::RemovalWork,
        "removal_work_files.action",
    ),
    (
        concat!(
            torrent_removal!(),
            "INSERT INTO removal_work_files (job_id, ordinal, path, action, state) VALUES ('{job}', 0, x'753a2f78', 'trash', ?1)"
        ),
        Read::RemovalWork,
        "removal_work_files.state",
    ),
    (
        concat!(
            torrent_removal!(),
            "INSERT INTO removal_work_files (job_id, ordinal, path, action, state) VALUES ('{job}', 0, CAST(?1 AS BLOB), 'trash', 'pending')"
        ),
        Read::RemovalWork,
        "removal_work_files.path",
    ),
    ("UPDATE jobs SET id = ?1", Read::Jobs, "jobs.id"),
    ("UPDATE jobs SET queue_id = ?1", Read::Job, "jobs.queue_id"),
    ("UPDATE jobs SET queue_id = ?1", Read::Counts, "jobs.queue_id"),
    ("UPDATE jobs SET state = ?1", Read::Counts, "jobs.state"),
    (
        "UPDATE jobs SET state = 'complete', completion_seq = 1, ages_from = NULL, id = ?1",
        Read::History,
        "jobs.id",
    ),
    ("UPDATE jobs SET id = ?1", Read::JobIds, "jobs.id"),
    ("UPDATE jobs SET state = ?1", Read::JobIdsByState, "jobs.state"),
    (
        "INSERT INTO checksums (job_id, position, algorithm, expected, scope, origin, resource_id) VALUES ('{job}', 0, 'sha256', x'00', 'whole', 'user', ?1)",
        Read::JobsByIds,
        "checksums.resource_id",
    ),
    (
        "INSERT INTO checksums (job_id, position, algorithm, expected, scope, origin, resource_id) VALUES ('{job}', 0, 'sha256', x'00', 'whole', 'user', ?1)",
        Read::Job,
        "checksums.resource_id",
    ),
    (plugin!("?1", "NULL", "''"), Read::Plugins, "plugins.id"),
    (
        plugin!("'a.plugin'", "?1", "''"),
        Read::Plugins,
        "plugins.disabled",
    ),
    (
        plugin!("'a.plugin'", "NULL", "?1"),
        Read::Plugins,
        "plugins.grants",
    ),
    ("UPDATE queues SET id = ?1", Read::Queues, "queues.id"),
    (
        "INSERT INTO resources (id, job_id, name, validator) VALUES (?1, '{job}', 'a', NULL)",
        Read::Resources,
        "resources.id",
    ),
    (
        "INSERT INTO torrents (job_id, kind, metainfo, magnet, placed, priorities) VALUES ('{job}', ?1, x'00', NULL, x'', x'')",
        Read::Torrent,
        "torrents.kind",
    ),
    (
        "INSERT INTO torrents (job_id, kind, metainfo, magnet, placed, priorities) VALUES ('{job}', NULL, NULL, NULL, CAST(x'ff' || ?1 AS BLOB), x'')",
        Read::Torrent,
        "torrents.placed",
    ),
    (
        "INSERT INTO torrents (job_id, kind, metainfo, magnet, placed, priorities) VALUES ('{job}', NULL, NULL, NULL, x'', CAST(?1 AS BLOB))",
        Read::Torrent,
        "torrents.priorities",
    ),
    (
        "INSERT INTO torrent_progress (job_id, pieces, have, uploaded, downloaded, seeded_for_ms) VALUES ('{job}', 3, CAST(?1 AS BLOB), 0, 0, 0)",
        Read::TorrentProgress,
        "torrent_progress.have",
    ),
    (
        "UPDATE jobs SET add_key = '0123456789abcdef0123456789abcdef', add_fingerprint = x'00', id = ?1",
        Read::HeldKeys,
        "jobs.id",
    ),
    (
        "UPDATE jobs SET add_key = '0123456789abcdef0123456789abcdef', add_fingerprint = CAST(?1 AS BLOB)",
        Read::HeldKeys,
        "jobs.add_fingerprint",
    ),
];
