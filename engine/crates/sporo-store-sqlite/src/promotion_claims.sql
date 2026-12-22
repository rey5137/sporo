-- D-79. Additive to layout 2. A claim spends its inputs and units and closes its run, with or without a result.
CREATE TABLE IF NOT EXISTS promotion_claims(
    test_key TEXT PRIMARY KEY NOT NULL, run_id TEXT NOT NULL UNIQUE, candidate TEXT NOT NULL,
    promotion_set_hash TEXT NOT NULL, test_settings_hash TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS promotion_claimed_inputs(input_hash TEXT PRIMARY KEY NOT NULL, test_key TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS promotion_claimed_units(unit_id TEXT PRIMARY KEY NOT NULL, test_key TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS promotion_results(test_key TEXT PRIMARY KEY NOT NULL, record_hash TEXT NOT NULL);
-- A row's units and the set identity it carries, so counts can skip a spent row without reading it.
CREATE TABLE IF NOT EXISTS promotion_rows(
    unit_id TEXT NOT NULL, input_hash TEXT NOT NULL, set_hash TEXT, PRIMARY KEY(unit_id,input_hash)
);

-- REPLACE can bypass DELETE triggers on other connections. Guard every unique key.
CREATE TRIGGER IF NOT EXISTS guard_promotion_claims_insert BEFORE INSERT ON promotion_claims
WHEN EXISTS(SELECT 1 FROM promotion_claims WHERE rowid=NEW.rowid OR test_key=NEW.test_key OR run_id=NEW.run_id)
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_claims_update BEFORE UPDATE ON promotion_claims
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_claims_delete BEFORE DELETE ON promotion_claims
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;

CREATE TRIGGER IF NOT EXISTS guard_promotion_claimed_inputs_insert BEFORE INSERT ON promotion_claimed_inputs
WHEN EXISTS(SELECT 1 FROM promotion_claimed_inputs WHERE rowid=NEW.rowid OR input_hash=NEW.input_hash)
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_claimed_inputs_update BEFORE UPDATE ON promotion_claimed_inputs
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_claimed_inputs_delete BEFORE DELETE ON promotion_claimed_inputs
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;

CREATE TRIGGER IF NOT EXISTS guard_promotion_claimed_units_insert BEFORE INSERT ON promotion_claimed_units
WHEN EXISTS(SELECT 1 FROM promotion_claimed_units WHERE rowid=NEW.rowid OR unit_id=NEW.unit_id)
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_claimed_units_update BEFORE UPDATE ON promotion_claimed_units
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_claimed_units_delete BEFORE DELETE ON promotion_claimed_units
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;

CREATE TRIGGER IF NOT EXISTS guard_promotion_results_insert BEFORE INSERT ON promotion_results
WHEN EXISTS(SELECT 1 FROM promotion_results WHERE rowid=NEW.rowid OR test_key=NEW.test_key)
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_results_update BEFORE UPDATE ON promotion_results
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_results_delete BEFORE DELETE ON promotion_results
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;

CREATE TRIGGER IF NOT EXISTS guard_promotion_rows_insert BEFORE INSERT ON promotion_rows
WHEN EXISTS(SELECT 1 FROM promotion_rows WHERE rowid=NEW.rowid
    OR (unit_id=NEW.unit_id AND input_hash=NEW.input_hash))
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_rows_update BEFORE UPDATE ON promotion_rows
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TRIGGER IF NOT EXISTS guard_promotion_rows_delete BEFORE DELETE ON promotion_rows
BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
