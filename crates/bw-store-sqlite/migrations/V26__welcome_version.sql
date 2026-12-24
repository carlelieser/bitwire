-- Schema v26: `welcome.version`, the welcome flow last finished or skipped
-- (FEATURES F-5.1). A data folder that already holds something the person
-- made counts as set up: it gets 1, so whoever used Bitwire before is not
-- greeted as new. That is a job; a settings row but those the engine
-- writes whatever the person does, so a setting the person set, or a mark
-- of something they did (a download once added, a request context sealed
-- for one, a browser's extension connected); a queue other than the
-- default one the engine made at its first start, which `queues.default`
-- names; or an installed plugin. A new folder runs this with none of them
-- and keeps the key absent, so the flow shows.
--
-- The marks that are no sign of use are listed as they were at v26
-- (`ENGINE_MARKS_AT_V26`, which a test holds to this list). A mark added
-- later goes into `ENGINE_MARKS` only, never here: the migration library
-- checksums this file, and a folder that applied it refuses to open once
-- it changes.

INSERT OR IGNORE INTO settings (key, value)
SELECT 'welcome.version', '1'
WHERE EXISTS (SELECT 1 FROM jobs)
   OR EXISTS (
       SELECT 1 FROM settings
       WHERE key NOT IN (
           'queues.default',
           'history.seen',
           'history.highest',
           'history.pending',
           'history.read',
           'history.ageing',
           'history.completions'
       )
   )
   OR EXISTS (
       SELECT 1 FROM queues
       WHERE id IS NOT (SELECT value FROM settings WHERE key = 'queues.default')
   )
   OR EXISTS (SELECT 1 FROM plugins);
