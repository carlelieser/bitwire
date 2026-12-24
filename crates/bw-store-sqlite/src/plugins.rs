//! Rows of `plugins`: one installed plugin each, with its package.

use bw_core::plugin::{Capability, PluginId};
use bw_core::ports::{DisabledReason, PluginRecord};
use bw_core::time::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::codec::{Column, corrupt};

const COLUMNS: &str =
    "id, version, manifest, digest, is_verified, disabled, grants, settings, installed_at, updated_at";

/// Inserts a row, or replaces every column of one.
const UPSERT: &str =
    "INSERT INTO plugins (id, version, manifest, digest, is_verified, disabled, grants, settings,
     installed_at, updated_at, package) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
     ON CONFLICT (id) DO UPDATE SET version = excluded.version, manifest = excluded.manifest,
     digest = excluded.digest, is_verified = excluded.is_verified, disabled = excluded.disabled,
     grants = excluded.grants, settings = excluded.settings, installed_at = excluded.installed_at,
     updated_at = excluded.updated_at, package = excluded.package";

/// Replaces every column of a row but its package.
const UPDATE: &str = "UPDATE plugins SET version = ?2, manifest = ?3, digest = ?4, is_verified = ?5,
     disabled = ?6, grants = ?7, settings = ?8, installed_at = ?9, updated_at = ?10 WHERE id = ?1";

pub fn all(connection: &mut Connection) -> rusqlite::Result<Vec<PluginRecord>> {
    let mut statement = connection.prepare(&format!("SELECT {COLUMNS} FROM plugins ORDER BY id"))?;
    let rows = statement.query_map([], record)?;
    rows.collect()
}

pub fn one(connection: &mut Connection, id: &PluginId) -> rusqlite::Result<Option<PluginRecord>> {
    let query = format!("SELECT {COLUMNS} FROM plugins WHERE id = ?1");
    connection.query_row(&query, [id.as_str()], record).optional()
}

pub fn package(connection: &mut Connection, id: &PluginId) -> rusqlite::Result<Option<Vec<u8>>> {
    connection
        .query_row(
            "SELECT package FROM plugins WHERE id = ?1",
            [id.as_str()],
            |row| row.get(0),
        )
        .optional()
}

/// Whether a row was written: false when there was no row to give a
/// package-less write to.
pub fn put(
    connection: &mut Connection,
    record: &PluginRecord,
    package: Option<&[u8]>,
) -> rusqlite::Result<bool> {
    let disabled = record.disabled.map(DisabledReason::name);
    let grants = encode_grants(&record.grants);
    let columns = params![
        record.id.as_str(),
        record.version,
        record.manifest,
        record.digest,
        record.is_verified,
        disabled,
        grants,
        record.settings,
        record.installed_at.0,
        record.updated_at.0,
    ];
    let Some(package) = package else {
        return Ok(connection.execute(UPDATE, columns)? > 0);
    };
    let mut values = columns.to_vec();
    values.push(&package);
    connection.execute(UPSERT, values.as_slice())?;
    Ok(true)
}

pub fn delete(connection: &mut Connection, id: &PluginId) -> rusqlite::Result<bool> {
    let deleted = connection.execute("DELETE FROM plugins WHERE id = ?1", [id.as_str()])?;
    Ok(deleted > 0)
}

fn encode_grants(grants: &[Capability]) -> String {
    let names: Vec<&str> = grants.iter().map(|capability| capability.name()).collect();
    names.join(" ")
}

fn record(row: &Row<'_>) -> rusqlite::Result<PluginRecord> {
    let id: String = row.get(0)?;
    let disabled: Option<String> = row.get(5)?;
    let grants: String = row.get(6)?;
    Ok(PluginRecord {
        id: id
            .parse()
            .map_err(|_| corrupt(Column::new("plugins", "id", 0), None, "it is not a plugin id"))?,
        version: row.get(1)?,
        manifest: row.get(2)?,
        digest: row.get(3)?,
        is_verified: row.get(4)?,
        disabled: disabled.map(|name| decode_reason(&name)).transpose()?,
        grants: grants
            .split_whitespace()
            .map(|name| {
                Capability::from_name(name).ok_or_else(|| {
                    corrupt(
                        Column::new("plugins", "grants", 6),
                        None,
                        "it names no capability",
                    )
                })
            })
            .collect::<rusqlite::Result<_>>()?,
        settings: row.get(7)?,
        installed_at: Timestamp(row.get(8)?),
        updated_at: Timestamp(row.get(9)?),
    })
}

fn decode_reason(name: &str) -> rusqlite::Result<DisabledReason> {
    DisabledReason::from_name(name)
        .ok_or_else(|| corrupt(Column::new("plugins", "disabled", 5), None, "it names no reason"))
}
