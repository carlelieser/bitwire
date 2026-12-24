//! The keys the engine writes into `settings` by itself (ARCHITECTURE
//! §8.1): its marks, never a setting the person set.

/// Every engine mark. A `settings` row under any other key is the person's.
/// A new mark goes here only, never into a migration already written.
pub const ENGINE_MARKS: &[&str] = &[
    "queues.default",
    "contexts.key_id",
    "history.started",
    "history.seen",
    "history.highest",
    "history.pending",
    "history.read",
    "history.ageing",
    "history.completions",
    "capture.connected",
];

/// The engine marks as schema v25 was written, which its SQL lists. The
/// migration library checksums each migration, so that list never changes
/// once released, and this one does not either.
pub const ENGINE_MARKS_AT_V25: &[&str] = &[
    "queues.default",
    "contexts.key_id",
    "history.started",
    "history.seen",
    "history.highest",
    "history.pending",
    "history.read",
    "history.ageing",
    "history.completions",
    "capture.connected",
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys the welcome migration leaves out, as its SQL lists them.
    fn left_out_by_the_welcome_migration() -> Vec<String> {
        let sql = include_str!("../migrations/V25__welcome_version.sql");
        let start = sql.find("NOT IN (").expect("the list of marks") + "NOT IN (".len();
        let end = start + sql[start..].find(')').expect("the list's end");
        let quoted = sql[start..end].split(',').map(str::trim);
        quoted.map(|key| key.trim_matches('\'').to_owned()).collect()
    }

    #[test]
    fn the_welcome_migration_leaves_out_exactly_the_marks_of_its_version() {
        let mut listed = left_out_by_the_welcome_migration();
        let mut marks: Vec<String> = ENGINE_MARKS_AT_V25.iter().map(|&key| key.to_owned()).collect();
        listed.sort();
        marks.sort();

        assert_eq!(listed, marks);
    }

    #[test]
    fn every_mark_of_the_welcome_migrations_version_is_still_a_mark() {
        let dropped: Vec<&&str> = ENGINE_MARKS_AT_V25
            .iter()
            .filter(|mark| !ENGINE_MARKS.contains(mark))
            .collect();

        assert!(dropped.is_empty(), "no longer marks: {dropped:?}");
    }
}
