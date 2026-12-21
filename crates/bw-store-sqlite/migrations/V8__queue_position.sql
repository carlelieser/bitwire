-- Schema v8: the order queues are listed in (FEATURES §5 "Sidebar").
-- Existing queues keep the order they were created in.

ALTER TABLE queues ADD COLUMN position INTEGER NOT NULL DEFAULT 0;

UPDATE queues SET position = (
    SELECT COUNT(*) FROM queues AS older WHERE older.id < queues.id
);
