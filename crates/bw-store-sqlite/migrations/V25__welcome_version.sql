-- Schema v25: `welcome.version`, the welcome flow last finished or skipped
-- (FEATURES F-5.1). A data folder that already holds a job, or a setting
-- the person set, counts as set up: it gets 1, so whoever used Bitwire
-- before is not greeted as new. The engine's own marks are not the
-- person's settings. A new folder runs this with no rows and keeps the key
-- absent, so the flow shows.

INSERT OR IGNORE INTO settings (key, value)
SELECT 'welcome.version', '1'
WHERE EXISTS (SELECT 1 FROM jobs)
   OR EXISTS (
       SELECT 1 FROM settings
       WHERE key NOT IN (
           'queues.default',
           'contexts.key_id',
           'history.started',
           'history.seen',
           'history.highest',
           'history.pending',
           'history.read',
           'history.ageing',
           'history.completions'
       )
   );
