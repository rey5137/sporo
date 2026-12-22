CREATE TABLE layout(singleton INTEGER PRIMARY KEY CHECK(singleton=1), version INTEGER NOT NULL);
CREATE TABLE facts(id INTEGER PRIMARY KEY, kind INTEGER NOT NULL, digest TEXT NOT NULL, blob_hash TEXT NOT NULL,
 payload BLOB NOT NULL, status INTEGER NOT NULL, expires_at INTEGER, collected INTEGER NOT NULL DEFAULT 0,
    UNIQUE(kind,digest));
CREATE TABLE edges(source INTEGER REFERENCES facts(id), kind INTEGER NOT NULL, digest TEXT NOT NULL,
 PRIMARY KEY(source,kind,digest));
CREATE TABLE orphans(blob_hash TEXT PRIMARY KEY, first_seen INTEGER NOT NULL);
CREATE TABLE decisions(id TEXT PRIMARY KEY,season TEXT NOT NULL,job_key TEXT NOT NULL,attempt INTEGER NOT NULL,
 seq INTEGER NOT NULL,kind TEXT NOT NULL, result TEXT NOT NULL);
CREATE TRIGGER immutable_facts BEFORE UPDATE OF id,kind,digest,blob_hash,payload,expires_at ON facts
 BEGIN SELECT RAISE(ABORT,'immutable fact'); END;
CREATE TABLE runs(fact INTEGER PRIMARY KEY REFERENCES facts(id), run_key TEXT NOT NULL, output_hash TEXT NOT NULL,
    fuel INTEGER NOT NULL, result_kind TEXT NOT NULL, trace_hash TEXT NOT NULL);
-- D-77. With a case hash a group gives the D-21 key. Leading with it keeps one output's rows on neighbouring pages.
CREATE TABLE result_groups(id INTEGER PRIMARY KEY, output_hash TEXT NOT NULL, simulator_id TEXT NOT NULL,
    settings_hash TEXT NOT NULL, UNIQUE(output_hash,simulator_id,settings_hash));
CREATE TABLE results(fact INTEGER PRIMARY KEY REFERENCES facts(id),
    group_id INTEGER NOT NULL REFERENCES result_groups(id));
CREATE TABLE result_index(group_id INTEGER NOT NULL REFERENCES result_groups(id),
    case_hash BLOB NOT NULL CHECK(length(case_hash)=32), batch INTEGER NOT NULL REFERENCES results(fact),
    position INTEGER NOT NULL, PRIMARY KEY(group_id,case_hash,batch)) WITHOUT ROWID;
CREATE TRIGGER drop_collected_results AFTER UPDATE OF collected ON facts WHEN NEW.collected=1
 AND EXISTS(SELECT 1 FROM results WHERE fact=NEW.id)
 BEGIN DELETE FROM result_index WHERE batch=NEW.id
    AND group_id=(SELECT group_id FROM results WHERE fact=NEW.id); END;
CREATE TABLE unit_records(fact INTEGER PRIMARY KEY REFERENCES facts(id), table_hash TEXT NOT NULL);
CREATE TABLE inputs(fact INTEGER PRIMARY KEY REFERENCES facts(id), input_hash TEXT NOT NULL, origin TEXT NOT NULL,
    day TEXT NOT NULL, niche TEXT NOT NULL, split TEXT NOT NULL CHECK(split IN ('train','promotion')));
CREATE TABLE input_cases(case_id TEXT PRIMARY KEY NOT NULL, input_hash TEXT NOT NULL,
    split TEXT NOT NULL CHECK(split IN ('train','promotion')));
CREATE TABLE input_units(unit_id TEXT PRIMARY KEY NOT NULL, tags_hash TEXT NOT NULL,
    split TEXT NOT NULL CHECK(split IN ('train','promotion')));
CREATE TABLE calls(fact INTEGER PRIMARY KEY REFERENCES facts(id), call_id TEXT NOT NULL, input_hash TEXT NOT NULL,
    senses_hash TEXT NOT NULL, fossil_id TEXT NOT NULL, output_hash TEXT NOT NULL);
CREATE TABLE pains(fact INTEGER PRIMARY KEY REFERENCES facts(id), pain_id TEXT NOT NULL, details_hash TEXT NOT NULL,
    input_hash TEXT NOT NULL);
CREATE TABLE fossils(fact INTEGER PRIMARY KEY REFERENCES facts(id), fossil_id TEXT NOT NULL, cand_id TEXT NOT NULL,
    bundle_hash TEXT NOT NULL, engine_signature TEXT NOT NULL);
CREATE TABLE elites(fact INTEGER PRIMARY KEY REFERENCES facts(id), elite_id TEXT NOT NULL, niche TEXT NOT NULL,
    season TEXT NOT NULL, rank INTEGER NOT NULL, cand_id TEXT NOT NULL);
CREATE TABLE seasons(fact INTEGER PRIMARY KEY REFERENCES facts(id), run_id TEXT NOT NULL, season_id TEXT NOT NULL, season_no INTEGER NOT
    NULL, seed TEXT NOT NULL, plan_hash TEXT NOT NULL, inputset_hash TEXT NOT NULL, senses_hash TEXT NOT NULL,
    organ_state_hash TEXT NOT NULL);
CREATE INDEX by_run ON seasons(run_id,season_no);
CREATE TABLE candidates(fact INTEGER PRIMARY KEY REFERENCES facts(id), cand_id TEXT NOT NULL, genome_hash TEXT NOT
    NULL, body_hash TEXT NOT NULL, season TEXT NOT NULL, niche TEXT NOT NULL, parent_ids TEXT NOT NULL);
CREATE TABLE ai_calls(fact INTEGER PRIMARY KEY REFERENCES facts(id), call_id TEXT NOT NULL, prompt_hash TEXT NOT
    NULL, sample_no INTEGER NOT NULL, model TEXT NOT NULL, params TEXT NOT NULL, response_hash TEXT NOT NULL, tokens
    INTEGER NOT NULL, cost INTEGER NOT NULL);
CREATE TABLE builds(fact INTEGER PRIMARY KEY REFERENCES facts(id), build_key TEXT NOT NULL, toolchain_id TEXT NOT
    NULL, body_hash TEXT NOT NULL, log_hash TEXT NOT NULL);
CREATE TABLE plans(fact INTEGER PRIMARY KEY REFERENCES facts(id), plan_hash TEXT NOT NULL, body_plan_hash TEXT NOT
    NULL, baseline_document_hash TEXT NOT NULL, score_plan_hash TEXT NOT NULL);
CREATE TABLE genomes(fact INTEGER PRIMARY KEY REFERENCES facts(id), genome_hash TEXT NOT NULL, genes TEXT NOT NULL);
CREATE TABLE scores(fact INTEGER PRIMARY KEY REFERENCES facts(id), score_key TEXT NOT NULL, run_set_hash TEXT NOT
    NULL, judge_version TEXT NOT NULL, score_plan_hash TEXT NOT NULL, gates TEXT NOT NULL, vector TEXT NOT NULL);
CREATE TABLE jobs(job_key TEXT PRIMARY KEY, kind TEXT,state TEXT,attempt INTEGER,lease_until INTEGER,result_hash TEXT);
CREATE TABLE promotion_tests(candidate TEXT,promotion_set_hash TEXT,test_settings_hash TEXT,verdict TEXT);
CREATE TABLE budget(scope TEXT,spend_limit INTEGER,used INTEGER);
CREATE TABLE deployments(env TEXT,fossil_id TEXT,seq INTEGER,not_after INTEGER,owner_signature BLOB);
CREATE TABLE devices(device_key TEXT PRIMARY KEY,person TEXT,enrolled_by TEXT,revoked_at INTEGER);
CREATE TABLE events(time INTEGER,actor TEXT,kind TEXT,payload_hash TEXT);
CREATE TABLE unit_sources(fact INTEGER REFERENCES unit_records(fact), result_set TEXT NOT NULL,
 PRIMARY KEY(fact,result_set));

CREATE TABLE blob_references(fact INTEGER REFERENCES facts(id), hash TEXT NOT NULL,
 PRIMARY KEY(hash,fact));
CREATE INDEX references_by_fact ON blob_references(fact);
CREATE TABLE result_runs(fact INTEGER REFERENCES results(fact), run_key TEXT NOT NULL,
 PRIMARY KEY(fact,run_key));
CREATE TABLE season_progress(fact INTEGER PRIMARY KEY REFERENCES seasons(fact), stage INTEGER NOT NULL DEFAULT 0);
CREATE TABLE season_states(fact INTEGER PRIMARY KEY REFERENCES facts(id), season_id TEXT UNIQUE NOT NULL,
 state_hash TEXT NOT NULL);
CREATE TRIGGER forward_only BEFORE UPDATE ON season_progress
 WHEN NEW.fact != OLD.fact OR OLD.stage >= 7 OR (NEW.stage != OLD.stage + 1 AND NEW.stage != 8)
 BEGIN SELECT RAISE(ABORT,'invalid season transition'); END;
