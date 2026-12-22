-- D-72. Derived index for count-only queries on V1 stores.
CREATE TABLE IF NOT EXISTS promotion_tags(
    tags_hash TEXT NOT NULL, name TEXT NOT NULL, value TEXT NOT NULL,
    PRIMARY KEY(tags_hash,name)
);
CREATE TRIGGER IF NOT EXISTS guard_promotion_tags_insert BEFORE INSERT ON promotion_tags
WHEN EXISTS(SELECT 1 FROM promotion_tags WHERE rowid=NEW.rowid OR (tags_hash=NEW.tags_hash AND name=NEW.name))
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_tags_update BEFORE UPDATE ON promotion_tags
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_tags_delete BEFORE DELETE ON promotion_tags
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
