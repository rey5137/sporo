use sporo_core::{hash::*, season::*};
/// AC-M1-17, AC-M1-05. D-63 byte vectors computed independently of the tuple encoder.
#[test]
fn search_vectors_and_separation() {
    let h = |n| Sha256([n; 32]);
    let search = Search {
        plan: PlanHash(h(1)),
        template: TemplateHash(h(2)),
        sim: SimId(h(3)),
        measures: MeasureId(h(4)),
        settings: SettingsHash(h(5)),
        sandbox: SettingsHash(h(6)),
        inputs: InputSetHash(h(7)),
        version: "version",
    };
    let run = search.id().unwrap();
    let season = season_id(run, 3);
    let child = cand_id(season, "north", 4).unwrap();
    let hashes = [
        run,
        season,
        child,
        elite_id(season, "north", child).unwrap(),
        job_key("test", season, child).unwrap().0,
        score_key(h(1), search.measures, ScorePlanHash(h(2)), 1).0,
        no_input().0,
    ];
    assert_eq!(
        hashes.map(|h| h.to_string()),
        [
            "3259499fabf618fc2b93aaf1271704c62710ab11e304dd57c08dc75f4c6b5b8e",
            "778c93a9ae91186549ffa807f4ddf95da5665d08fe9c8f3d486e9f088a0bca2c",
            "7e9debad1fff2b5d4f6e6d94a6b8047eed48e80ad76dcf83008ff178b8a43657",
            "33a3601979e5673ffb14d9848c4f3e671c284ef841e3aa3c85089f0571c67793",
            "741cb7a54bb052dbbcbfdf4044adbc120d1629901a89c809801fed6be94ed4a7",
            "672a861f18f5db02421075d6079365a79ed3622b96bc346c6c512457974945bc",
            "3eca02cb027c8ca9780124735b782e70683e063d554b0ef0130415740cf25755"
        ]
    );
    for other in [
        Search {
            plan: PlanHash(h(0)),
            ..search
        },
        Search {
            template: TemplateHash(h(0)),
            ..search
        },
        Search {
            sim: SimId(h(0)),
            ..search
        },
        Search {
            measures: MeasureId(h(0)),
            ..search
        },
        Search {
            settings: SettingsHash(h(0)),
            ..search
        },
        Search {
            sandbox: SettingsHash(h(0)),
            ..search
        },
        Search {
            inputs: InputSetHash(h(0)),
            ..search
        },
        Search {
            version: "new",
            ..search
        },
    ] {
        assert_ne!(other.id().unwrap(), run);
    }
}
