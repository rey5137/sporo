//! Payload coverage for storage and cleanup (R-STO-03..05).
use sporo_core::{hash::*, store::*};

/// AC-M1-12, AC-M1-13, AC-M1-17, AC-M1-29, AC-M1-35. Allocate a distinct digest for each field,
/// including each parent. Only the fact's own identity may be absent from its references.
#[test]
fn every_payload_hash_is_accounted_for() {
    let mut count = 0u8;
    let mut next = || {
        count += 1;
        Sha256([count; 32])
    };
    let facts = [
        Fact::Run {
            run_key: RunKey(next()),
            trace_hash: next(),
            fuel: 1,
            result_kind: "ok".into(),
        },
        Fact::Result {
            batch_hash: next(),
            cases: vec![next(), next()],
            simulator_id: SimId(next()),
            settings_hash: SettingsHash(next()),
        },
        Fact::Units { table_hash: next() },
        Fact::Input {
            input_hash: InputHash(next()),
            row_hash: next(),
            origin: "real".into(),
            day: "1".into(),
            niche: "n".into(),
            split: Split::Train,
        },
        Fact::Call {
            call_id: next(),
            input_hash: InputHash(next()),
            senses_hash: SensesHash(next()),
            fossil_id: next(),
        },
        Fact::Pain {
            pain_id: next(),
            input_hash: InputHash(next()),
        },
        Fact::Fossil {
            fossil_id: next(),
            cand_id: next(),
            engine_signature: "s".into(),
            blobs: vec![next(), next()],
        },
        Fact::Elite {
            elite_id: next(),
            niche: "n".into(),
            season: next(),
            rank: 1,
            cand_id: next(),
        },
        Fact::Season {
            run_id: Sha256([0; 32]),
            season_id: next(),
            season_no: 1,
            seed: "1".into(),
            plan_hash: PlanHash(next()),
            inputset_hash: InputSetHash(next()),
            senses_hash: SensesHash(next()),
            organ_state_hash: StateHash(next()),
        },
        Fact::Candidate {
            cand_id: next(),
            genome_hash: GenomeHash(next()),
            body_hash: BodyHash(next()),
            season: next(),
            niche: "n".into(),
            parent_ids: vec![next(), next()],
        },
        Fact::AiCall {
            call_id: next(),
            prompt_hash: PromptHash(next()),
            sample_no: 1,
            model: "m".into(),
            params: "{}".into(),
            tokens: 1,
            cost: 1,
        },
        Fact::Build {
            build_key: BuildKey(next()),
            toolchain_id: "t".into(),
            body_hash: BodyHash(next()),
        },
        Fact::Plan {
            plan_hash: PlanHash(next()),
            body_plan_hash: BodyPlanHash(next()),
            baseline_document_hash: next(),
            score_plan_hash: ScorePlanHash(next()),
        },
        Fact::Genome {
            genome_hash: GenomeHash(next()),
            genes: "{}".into(),
        },
        Fact::Score {
            score_key: ScoreKey(next()),
            run_set_hash: next(),
            judge_version: "1".into(),
            score_plan_hash: ScorePlanHash(next()),
            gates: "[]".into(),
            vector: "[]".into(),
        },
        Fact::After {
            season: next(),
            state: StateHash(next()),
        },
    ];
    assert_eq!(facts.each_ref().map(|f| f.key().0), Kind::ALL);
    let mut expected = (1..=count).map(|i| Sha256([i; 32]));
    for fact in facts {
        let (mut hashes, keys) = references(&fact);
        // An unrelated open season retains even otherwise unreferenced search facts.
        let key = fact.key();
        let row = Row {
            kind: key.0,
            fact: fact.clone(),
            blob: key.1,
            links: keys.clone(),
            status: Status::Saved,
            expires_at: None,
        };
        let rows = [(key, row)].into();
        let keep = reachable(&rows, 0, &[Sha256([255; 32])].into());
        let search = !matches!(key.0, Kind::Pain | Kind::Call | Kind::AiCall | Kind::Fossil);
        assert_eq!(keep.contains(&key.1), search, "{:?}", key.0);
        if search {
            assert!(hashes.iter().all(|h| keep.contains(h)));
        }
        assert_eq!(
            reachable(&rows, 0, &Default::default()).contains(&key.1),
            key.0 == Kind::Input
        );
        hashes.extend(keys.into_iter().map(|key| key.1));
        hashes.sort();
        assert_eq!(Some(fact.key().1), expected.next(), "{:?}", fact.key().0);
        for hash in hashes {
            assert_eq!(Some(hash), expected.next(), "{:?}", fact.key().0);
        }
    }
    assert_eq!(expected.next(), None);
}
