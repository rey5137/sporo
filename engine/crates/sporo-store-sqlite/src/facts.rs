//! Typed projections of immutable facts (R-STO-01).
use super::*;
pub(super) fn project(db: &Connection, id: i64, blob: Sha256, fact: &Fact) -> Result<()> {
    match fact {
        Fact::After { season, state } => db.execute(
            "INSERT INTO season_states VALUES (?,?,?)",
            params![id, season.to_string(), state.0.to_string()],
        ),
        Fact::Run {
            trace_hash,
            run_key,
            fuel,
            result_kind,
        } => db.execute(
            "INSERT INTO runs VALUES (?,?,?,?,?,?)",
            params![
                id,
                run_key.0.to_string(),
                blob.to_string(),
                fuel,
                result_kind,
                trace_hash.to_string()
            ],
        ),
        Fact::Result {
            result_key,
            case_hash,
            simulator_id,
            settings_hash,
        } => db
            .prepare_cached("INSERT INTO results VALUES (?,?,?,?,?,?)")
            .map_err(super::db)?
            .execute(params![
                id,
                result_key.0.to_string(),
                blob.to_string(),
                case_hash.to_string(),
                simulator_id.0.to_string(),
                settings_hash.0.to_string()
            ]),
        Fact::Units { table_hash } => db.execute(
            "INSERT INTO unit_records VALUES (?,?)",
            params![id, table_hash.to_string()],
        ),
        Fact::Input {
            input_hash,
            origin,
            day,
            niche,
            split,
            ..
        } => db.execute(
            "INSERT INTO inputs VALUES (?,?,?,?,?,?)",
            params![
                id,
                input_hash.0.to_string(),
                origin,
                day,
                niche,
                match split {
                    Split::Train => "train",
                    Split::Promotion => "promotion",
                }
            ],
        ),
        Fact::Call {
            call_id,
            input_hash,
            senses_hash,
            fossil_id,
        } => db.execute(
            "INSERT INTO calls VALUES (?,?,?,?,?,?)",
            params![
                id,
                call_id.to_string(),
                input_hash.0.to_string(),
                senses_hash.0.to_string(),
                fossil_id.to_string(),
                blob.to_string()
            ],
        ),
        Fact::Pain {
            pain_id,
            input_hash,
        } => db.execute(
            "INSERT INTO pains VALUES (?,?,?,?)",
            params![
                id,
                pain_id.to_string(),
                blob.to_string(),
                input_hash.0.to_string()
            ],
        ),
        Fact::Fossil {
            fossil_id,
            cand_id,
            engine_signature,
        } => db.execute(
            "INSERT INTO fossils VALUES (?,?,?,?,?)",
            params![
                id,
                fossil_id.to_string(),
                cand_id.to_string(),
                blob.to_string(),
                engine_signature
            ],
        ),
        Fact::Elite {
            elite_id,
            niche,
            season,
            rank,
            cand_id,
        } => db.execute(
            "INSERT INTO elites VALUES (?,?,?,?,?,?)",
            params![
                id,
                elite_id.to_string(),
                niche,
                season.to_string(),
                rank,
                cand_id.to_string()
            ],
        ),
        Fact::Season {
            run_id,
            season_id,
            season_no,
            seed,
            plan_hash,
            inputset_hash,
            senses_hash,
            organ_state_hash,
        } => db.execute(
            "INSERT INTO seasons VALUES (?,?,?,?,?,?,?,?,?)",
            params![
                id,
                run_id.to_string(),
                season_id.to_string(),
                season_no,
                seed,
                plan_hash.0.to_string(),
                inputset_hash.0.to_string(),
                senses_hash.0.to_string(),
                organ_state_hash.0.to_string()
            ],
        ),
        Fact::Candidate {
            cand_id,
            genome_hash,
            body_hash,
            season,
            niche,
            parent_ids,
        } => db.execute(
            "INSERT INTO candidates VALUES (?,?,?,?,?,?,?)",
            params![
                id,
                cand_id.to_string(),
                genome_hash.0.to_string(),
                body_hash.0.to_string(),
                season.to_string(),
                niche,
                serde_json::to_string(parent_ids).map_err(|_| Error::Corrupt)?
            ],
        ),
        Fact::AiCall {
            call_id,
            prompt_hash,
            sample_no,
            model,
            params,
            tokens,
            cost,
        } => db.execute(
            "INSERT INTO ai_calls VALUES (?,?,?,?,?,?,?,?,?)",
            params![
                id,
                call_id.to_string(),
                prompt_hash.0.to_string(),
                sample_no,
                model,
                params,
                blob.to_string(),
                tokens,
                cost
            ],
        ),
        Fact::Build {
            build_key,
            toolchain_id,
            body_hash,
        } => db.execute(
            "INSERT INTO builds VALUES (?,?,?,?,?)",
            params![
                id,
                build_key.0.to_string(),
                toolchain_id,
                body_hash.0.to_string(),
                blob.to_string()
            ],
        ),
        Fact::Plan {
            plan_hash,
            body_plan_hash,
            baseline_document_hash,
            score_plan_hash,
        } => db.execute(
            "INSERT INTO plans VALUES (?,?,?,?,?)",
            params![
                id,
                plan_hash.0.to_string(),
                body_plan_hash.0.to_string(),
                baseline_document_hash.to_string(),
                score_plan_hash.0.to_string(),
            ],
        ),
        Fact::Genome { genome_hash, genes } => db.execute(
            "INSERT INTO genomes VALUES (?,?,?)",
            params![id, genome_hash.0.to_string(), genes],
        ),
        Fact::Score {
            score_key,
            run_set_hash,
            judge_version,
            score_plan_hash,
            gates,
            vector,
        } => db.execute(
            "INSERT INTO scores VALUES (?,?,?,?,?,?,?)",
            params![
                id,
                score_key.0.to_string(),
                run_set_hash.to_string(),
                judge_version,
                score_plan_hash.0.to_string(),
                gates,
                vector
            ],
        ),
    }
    .map_err(super::db)?;
    Ok(())
}
