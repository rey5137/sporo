//! AC-M1-37, INV-1. What a search leaves behind when it proposes a fossil, crashes or runs again (D-82).
use sporo_core::{
    fossil::Fossil,
    hash::Sha256,
    store::{Key, Kind, MetaStore, Status},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

#[path = "support/project.rs"]
mod project;
use project::*;

const EXE: &str = env!("CARGO_BIN_EXE_sporo");

/// A project whose promotion set is imported, in a repository of its own.
fn ready(mode: &str) -> Project {
    let p = Project::new(mode);
    p.import("promotion", &rows(1));
    fs::create_dir(p.0.join(".git")).unwrap();
    fs::write(p.0.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(p.0.join(".git/index"), b"DIRC\0\0\0\x02").unwrap();
    p
}
/// The name and bytes of the only file in `fossils/`.
fn fossil(p: &Project) -> (String, Vec<u8>) {
    let mut names: Vec<_> = fs::read_dir(p.0.join("fossils"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    let name = format!("fossils/{}", names.remove(0));
    let bytes = fs::read(p.0.join(&name)).unwrap();
    (name, bytes)
}
fn crash(p: &Project, step: &str) -> Output {
    Command::new(EXE)
        .current_dir(&p.0)
        .args(["run", "setup.toml"])
        .env("SPORO_TEST_CRASH", step)
        .output()
        .unwrap()
}
/// The changed, added and removed files outside the store.
fn changed(
    before: &BTreeMap<PathBuf, Vec<u8>>,
    after: &BTreeMap<PathBuf, Vec<u8>>,
) -> BTreeSet<PathBuf> {
    let names = before.keys().chain(after.keys());
    names
        .filter(|name| !name.starts_with(".sporo") && before.get(*name) != after.get(*name))
        .cloned()
        .collect()
}
fn status(p: &Project) -> Vec<Status> {
    let store = p.store();
    let keys = store.keys().unwrap().into_iter();
    keys.filter(|k| k.0 == Kind::Fossil)
        .map(|k| store.read(k, 0).unwrap().status)
        .collect()
}

/// AC-M1-37. A search changes only its store and, on a pass, one new file in `fossils/`. The commands
/// change nothing but the bundle they are asked for, and need no owner process and no runner.
#[test]
fn ac_m1_37_writes_only_store_and_fossil() {
    for (mode, verdict) in [("climb", "promotion pass "), ("flat", "promotion fail ")] {
        let p = ready(mode);
        let before = p.files();
        assert!(before.contains_key(Path::new(".git/HEAD")));
        let report = p.search(true);
        assert!(last(&report).starts_with(verdict), "{report}");
        let after = p.files();
        if verdict == "promotion fail " {
            assert_eq!(changed(&before, &after), BTreeSet::new());
            assert!(!p.0.join("fossils").exists());
            assert_eq!(status(&p), []);
            continue;
        }
        let (name, bytes) = fossil(&p);
        assert_eq!(changed(&before, &after), [PathBuf::from(&name)].into());
        assert_eq!(report.lines().last(), Some(&*format!("fossil {name}")));
        let read = Fossil::read(&bytes).unwrap();
        let id = read.id();
        assert_eq!(name, format!("fossils/bot_matches-{id}.toml"));
        assert_eq!(status(&p), [Status::Proposed]);
        let head = &read.draft.head;
        assert_eq!((head.run, head.candidate), ids(&report));
        let numbers = (read.promotion.lower, read.promotion.whole);
        assert!(last(&report).contains(&format!("lower {} whole {} ", numbers.0, numbers.1)));
        assert_eq!(read.promotion.inputs, set_hash(&rows(1)));

        // Alone in a folder there is no runner to start, and a dead owner cannot answer.
        let alone = p.0.join("bin/sporo");
        fs::create_dir(p.0.join("bin")).unwrap();
        fs::copy(EXE, &alone).unwrap();
        p.control("record dead");
        // An ordinary open would add the table that an older store lacks.
        p.sql("DROP TABLE promotion_results");
        let before = p.files();
        let run = |args: &[&str]| {
            let out = p.exec(&alone, args);
            assert!(out.status.success(), "{}", text(&out));
            text(&out)
        };
        assert_eq!(
            run(&["fossil", "check", &name]),
            format!("fossil {id} ok\n")
        );
        assert_eq!(before, p.files());
        let exported = run(&["fossil", "export", &name, "out"]);
        let hash = read.bundle_hash().0;
        assert_eq!(exported, format!("bundle out bundle_hash {hash}\n"));
        let after = p.files();
        assert_eq!(changed(&before, &after), [PathBuf::from("out")].into());
        let store = |files: &BTreeMap<PathBuf, Vec<u8>>| {
            let kept = files.iter().filter(|(n, _)| n.starts_with(".sporo"));
            kept.map(|(n, b)| (n.clone(), b.clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(store(&before), store(&after));
        assert!(run(&["fossil", "check", "out"]).starts_with(&format!("fossil {id} ok (")));
        assert!(
            !p.exec(&alone, &["fossil", "export", &name, "out"])
                .status
                .success()
        );
        assert_eq!(after, p.files());
    }
}

/// INV-1, AC-M1-37. The same setup gives the same fossil and bundle bytes in every project and for
/// any number of workers.
#[test]
fn inv_1_same_fossil_for_any_workers() {
    let made: Vec<_> = std::thread::scope(|s| {
        let runs = ["1", "1", "4"].map(|workers| {
            s.spawn(move || {
                let p = ready("climb");
                p.cli(&["run", "setup.toml", "--workers", workers], true);
                let (name, bytes) = fossil(&p);
                p.cli(&["fossil", "export", &name, "out"], true);
                (name, bytes, fs::read(p.0.join("out")).unwrap())
            })
        });
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    assert_eq!(made[0], made[1], "the same setup twice");
    assert_eq!(made[0], made[2], "one and four workers");
}

/// AC-M1-37. A crash at any step of the fossil is finished by the same command, with the same bytes.
/// Before the test the crash leaves the promotion set unspent.
#[cfg(debug_assertions)]
#[test]
fn ac_m1_37_every_crash_is_finished() {
    let clean = ready("climb");
    let report = clean.search(true);
    let expected = fossil(&clean);
    let steps = [
        "closed",
        "built",
        "checked",
        "sealed",
        "saved",
        "proposed",
        "partial",
        "synced",
        "linked",
        "published",
    ];
    std::thread::scope(|s| {
        for (i, step) in steps.iter().enumerate() {
            let (report, expected) = (&report, &expected);
            s.spawn(move || {
                let p = ready("climb");
                let before = p.files();
                let out = crash(&p, step);
                assert_eq!(out.status.code(), Some(86), "{step}: {}", text(&out));
                let claims = if i < 3 { "0" } else { "1" };
                assert_eq!(p.count("promotion_claims"), claims, "{step}");
                assert_eq!(status(&p).len(), usize::from(i >= 5), "{step}");
                // A half-written file never has the fossil's name.
                let name = Path::new(&expected.0);
                assert_eq!(p.0.join(name).exists(), i >= 8, "{step}");
                if i >= 8 {
                    assert_eq!(fs::read(p.0.join(name)).unwrap(), expected.1, "{step}");
                }
                let left = changed(&before, &p.files());
                assert_eq!(
                    left.iter().any(|n| n != name),
                    (6..9).contains(&i),
                    "{step} {left:?}"
                );

                assert_eq!(&p.search(true), report, "{step}");
                assert_eq!(&fossil(&p), expected, "{step}");
                assert_eq!(status(&p), [Status::Proposed], "{step}");
                assert_eq!(p.count("promotion_claims"), "1", "{step}");
                assert_eq!(
                    changed(&before, &p.files()),
                    [name.to_owned()].into(),
                    "{step}"
                );
            });
        }
    });
}

/// AC-M1-37. A repeated search restores its file, and leaves a file with other bytes and a further
/// status of the row alone.
#[test]
fn ac_m1_37_repeats_restore_and_never_replace() {
    let p = ready("climb");
    let report = p.search(true);
    let (name, bytes) = fossil(&p);
    let path = p.0.join(&name);
    let temporary = p.0.join(
        name.replace("fossils/", "fossils/.")
            .replace(".toml", ".tmp"),
    );

    // The row has moved on. Nothing moves it back.
    let mut store = p.store();
    let mut keys = store.keys().unwrap().into_iter();
    let key: Key = keys.find(|k| k.0 == Kind::Fossil).unwrap();
    let blobs = sporo_store_fs::Folder::existing(p.0.join(".sporo/blobs")).unwrap();
    store
        .status(&blobs, key, Status::Proposed, Status::Confirmed, 0)
        .unwrap();
    store
        .status(&blobs, key, Status::Confirmed, Status::Live, 0)
        .unwrap();
    drop(store);
    assert_eq!(p.search(true), report);
    assert_eq!(status(&p), [Status::Live]);

    // Deleted, also with a temporary file of a crash beside it, and with one beside a whole file.
    for (keep, junk) in [(false, false), (false, true), (true, true)] {
        if !keep {
            fs::remove_file(&path).unwrap();
        }
        if junk {
            fs::write(&temporary, "half").unwrap();
        }
        assert_eq!(p.search(true), report);
        assert_eq!(fossil(&p), (name.clone(), bytes.clone()));
    }
    fs::remove_dir_all(p.0.join("fossils")).unwrap();
    assert_eq!(p.search(true), report);
    assert_eq!(fossil(&p).1, bytes);
    assert_eq!(status(&p), [Status::Live]);

    // Another file under the name stays, whatever it is.
    fs::write(&path, "mine").unwrap();
    let text = p.search(false);
    assert!(text.contains(&format!("SP0097 {name} ")), "{text}");
    assert!(
        text.contains("same engine version, train inputs and simulator"),
        "{text}"
    );
    assert_eq!(fossil(&p).1, b"mine");
    #[cfg(unix)]
    {
        let real = p.0.join("real");
        fs::write(&real, &bytes).unwrap();
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        assert!(p.search(false).contains("SP0097"));
        assert!(path.symlink_metadata().unwrap().is_symlink());
    }

    // A file in the place of the folder: the pass is recorded, and the repeat needs no new set.
    fs::remove_dir_all(p.0.join("fossils")).unwrap();
    fs::write(p.0.join("fossils"), "mine").unwrap();
    let text = p.search(false);
    assert!(text.contains("SP0096 "), "{text}");
    assert!(
        text.contains("same engine version, train inputs and simulator"),
        "{text}"
    );
    assert_eq!(fs::read(p.0.join("fossils")).unwrap(), b"mine");
    fs::remove_file(p.0.join("fossils")).unwrap();
    assert_eq!(p.search(true), report);
    assert_eq!(fossil(&p).1, bytes);
    assert_eq!(p.count("promotion_claims"), "1");
}

/// AC-M1-37. A filesystem without hard links still gets its fossil, and no file is replaced there.
#[cfg(all(debug_assertions, unix))]
#[test]
fn ac_m1_37_publishes_without_hard_links() {
    let p = ready("climb");
    let before = p.files();
    let run = |args: &[&str]| {
        let mut command = Command::new(EXE);
        let command = command.current_dir(&p.0).args(args);
        command.env("SPORO_TEST_NO_LINK", "1").output().unwrap()
    };
    let search = ["run", "setup.toml"];
    let out = run(&search);
    assert!(out.status.success(), "{}", text(&out));
    let (name, bytes) = fossil(&p);
    let only = BTreeSet::from([PathBuf::from(&name)]);
    assert_eq!(changed(&before, &p.files()), only);
    assert_eq!(run(&search).stdout, out.stdout);
    assert_eq!(fossil(&p), (name.clone(), bytes));

    fs::write(p.0.join(&name), "mine").unwrap();
    let refused = run(&search);
    assert!(text(&refused).contains("SP0097 "), "{}", text(&refused));
    assert_eq!(fossil(&p), (name.clone(), b"mine".to_vec()));
    // A link that leads nowhere is also a file someone put there.
    fs::remove_file(p.0.join(&name)).unwrap();
    std::os::unix::fs::symlink("nowhere", p.0.join(&name)).unwrap();
    assert!(!run(&search).status.success());
    assert!(p.0.join(&name).is_symlink());
    assert_eq!(fs::read_dir(p.0.join("fossils")).unwrap().count(), 1);

    fs::remove_file(p.0.join(&name)).unwrap();
    assert!(run(&search).status.success());
    assert!(run(&["fossil", "export", &name, "out"]).status.success());
    let bundle = fs::read(p.0.join("out")).unwrap();
    fs::write(p.0.join("out"), "mine").unwrap();
    let refused = run(&["fossil", "export", &name, "out"]);
    assert!(text(&refused).contains("SP0098 "), "{}", text(&refused));
    assert_eq!(fs::read(p.0.join("out")).unwrap(), b"mine");
    fs::remove_file(p.0.join("out")).unwrap();
    assert!(run(&["fossil", "export", &name, "out"]).status.success());
    assert_eq!(fs::read(p.0.join("out")).unwrap(), bundle);
    fs::remove_file(p.0.join("out")).unwrap();
    assert_eq!(changed(&before, &p.files()), only);
}

/// Damage the saved recordings of every score. Return their paths and bytes.
fn damage_recordings(p: &Project) -> Vec<(PathBuf, Vec<u8>)> {
    let store = p.store();
    let scores = store.keys().unwrap().into_iter();
    let scores: BTreeSet<_> = scores
        .filter(|k| k.0 == Kind::Score)
        .map(|k| store.read(k, 0).unwrap().blob)
        .collect();
    let damage = |hash: Sha256| {
        let path = p.0.join(".sporo/blobs").join(hash.to_string());
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, "damaged").unwrap();
        (path, bytes)
    };
    scores.into_iter().map(damage).collect()
}

/// D-79 item 12. A tested run repeats its line without its history. Only a pass needs that for its
/// fossil, and stops after the line.
#[test]
fn ac_m1_37_a_tested_run_repeats_its_result() {
    for mode in ["flat", "climb"] {
        let p = ready(mode);
        let report = p.search(true);
        let lost = damage_recordings(&p);
        assert!(!lost.is_empty());
        if mode == "flat" {
            assert!(last(&report).starts_with("promotion fail "), "{report}");
            assert_eq!(p.search(true), report);
            continue;
        }
        let kept = fossil(&p);
        fs::remove_dir_all(p.0.join("fossils")).unwrap();
        let text = p.search(false);
        let (lines, error) = text
            .split_once("SP0096 the fossil is not finished: ")
            .expect(&text);
        assert!(report.starts_with(lines), "{text}");
        assert!(
            lines.lines().last().unwrap().starts_with("promotion pass "),
            "{text}"
        );
        assert!(
            error.contains("the store has a damaged recording "),
            "{text}"
        );
        assert!(!p.0.join("fossils").exists());
        for (path, bytes) in lost {
            fs::write(path, bytes).unwrap();
        }
        assert_eq!(p.search(true), report);
        assert_eq!(fossil(&p), kept);
        assert_eq!(p.count("promotion_claims"), "1");
    }
}

/// AC-M1-37. The project of a fossil is the one its path names, also when a link leads elsewhere.
#[cfg(unix)]
#[test]
fn ac_m1_37_finds_the_project_of_the_given_path() {
    let p = ready("climb");
    p.search(true);
    let (name, _) = fossil(&p);
    // Another project, with a store of its own that lacks this fossil's parts.
    let other = Project::new("climb");
    let away = other.0.join("shared");
    fs::rename(p.0.join("fossils"), &away).unwrap();
    std::os::unix::fs::symlink(&away, p.0.join("fossils")).unwrap();
    assert!(p.cli(&["fossil", "check", &name], true).ends_with(" ok\n"));
    p.cli(&["fossil", "export", &name, "out"], true);
    let shared = name.replace("fossils/", "shared/");
    assert!(
        other
            .cli(&["fossil", "check", &shared], false)
            .contains("SP0092 ")
    );

    // The project a `..` leaves is not the project of a file outside it.
    let lone = std::env::temp_dir().join(format!("lone-{}", std::process::id()));
    fs::create_dir(&lone).unwrap();
    let lone = Project(lone.canonicalize().unwrap());
    fs::copy(p.0.join(&name), lone.0.join("file")).unwrap();
    let out = format!("../{}/file", lone.0.file_name().unwrap().to_str().unwrap());
    assert!(p.cli(&["fossil", "check", &out], false).contains("SP0007 "));
    let own = format!("habitats/../{name}");
    assert!(p.cli(&["fossil", "check", &own], true).ends_with(" ok\n"));
}

/// D-82 item 1, R-STO-09. A finished run whose recordings are gone spends no promotion set. An older
/// store, whose elites have no links to their scores, still gets its fossil.
#[cfg(debug_assertions)]
#[test]
fn ac_m1_37_checks_before_the_set_is_spent() {
    let clean = ready("climb");
    let report = clean.search(true);

    let p = ready("climb");
    assert_eq!(crash(&p, "closed").status.code(), Some(86));
    let elites = format!(
        "kind={} AND source IN (SELECT id FROM facts WHERE kind={})",
        Kind::Score as u8,
        Kind::Elite as u8
    );
    let links = format!("SELECT count(*) FROM edges WHERE {elites}");
    assert_ne!(p.sql(&links), ["0"]);
    p.sql(&format!(
        "DROP TRIGGER guard_edges_DELETE;DELETE FROM edges WHERE {elites}"
    ));
    assert_eq!(p.sql(&links), ["0"]);

    let saved = damage_recordings(&p);
    let text = p.search(false);
    assert!(
        text.contains("SP0095 no promotion test was started: "),
        "{text}"
    );
    assert_eq!(p.count("promotion_claims"), "0");
    assert_eq!(p.count("promotion_tests"), "0");
    assert!(!p.0.join("fossils").exists());
    for (path, bytes) in &saved {
        fs::write(path, bytes).unwrap();
    }
    assert_eq!(p.search(true), report);
    assert_eq!(fossil(&p), fossil(&clean));
    let (name, _) = fossil(&p);
    p.cli(&["fossil", "check", &name], true);

    // The commands name what a damaged or absent store lacks, and create none.
    for (path, _) in &saved {
        fs::write(path, "damaged").unwrap();
    }
    let text = p.cli(&["fossil", "check", &name], false);
    assert!(
        text.contains(":1: SP0092 the store has a damaged recording "),
        "{text}"
    );
    let text = p.cli(&["fossil", "export", &name, "out"], false);
    assert!(
        text.contains("SP0092 ") && !p.0.join("out").exists(),
        "{text}"
    );
    fs::remove_dir_all(p.0.join(".sporo")).unwrap();
    let text = p.cli(&["fossil", "check", &name], false);
    assert!(
        text.contains(":1: SP0092 this project has no store"),
        "{text}"
    );
    assert!(!p.0.join(".sporo").exists());
}
